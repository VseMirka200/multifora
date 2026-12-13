use chrono::Local;
use multifora::craft::{
    Convert, Craft, ExportProgress, FileRevision, Folder, MergeFormat, Output, PdfMethod,
};
use multifora::formats::{Engine, Family};
use multifora::rename::{self, Entry, Rule};
use multifora::updates;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;

pub(super) enum Job {
    Rename(Vec<Entry>),
    Convert {
        files: Vec<(PathBuf, ExportProgress)>,
        source: Option<String>,
        target: String,
        family: Option<Family>,
        folder: Folder,
        sample: bool,
    },
    Merge {
        files: Vec<PathBuf>,
        target: PathBuf,
        format: MergeFormat,
        pages: Vec<(usize, usize)>,
        revisions: Option<Vec<FileRevision>>,
    },
    Compress {
        files: Vec<PathBuf>,
        folder: Folder,
        quality: u8,
        method: PdfMethod,
        replace: bool,
    },
    Engines,
    CheckUpdate {
        quiet: bool,
    },
    DownloadUpdate(updates::Release),
}

impl Job {
    pub fn auto_clear_key(&self) -> Option<&'static str> {
        match self {
            Self::Rename(_) => Some("rename"),
            Self::Convert { sample: false, .. } => Some("convert"),
            Self::Compress { .. } => Some("compress"),
            _ => None,
        }
    }
}

pub(super) enum Event {
    Log(String),
    Output { output: Output, add_to_queue: bool },
    Renamed(Vec<(PathBuf, PathBuf)>),
    Retry(Box<Job>),
    Update(updates::Release),
    Installer(updates::Installer),
    Succeeded,
    Done,
}

pub(super) struct Active {
    pub receiver: Receiver<Event>,
    pub cancelled: Arc<AtomicBool>,
}

pub(super) fn start(job: Job) -> io::Result<Active> {
    let (sender, receiver) = mpsc::channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let flag = cancelled.clone();
    thread::Builder::new()
        .name("multifora-operation".to_owned())
        .spawn(move || {
            let notify = |event| {
                let _ = sender.send(event);
            };
            let stop = || flag.load(Ordering::Relaxed);
            let log = |message| notify(Event::Log(message));
            let failed = Cell::new(false);
            let eligible_for_clear = job.auto_clear_key().is_some();
            let report = |path: &Path, error: io::Error| {
                failed.set(true);
                if error.kind() != io::ErrorKind::Interrupted {
                    log(format!("{} — {error}", path.display()));
                }
            };
            let result = (|| {
                match job {
                    Job::Rename(entries) => {
                        let result = rename::execute(&entries, stop, |index| {
                            log(format!("Переименование {}/{}", index + 1, entries.len()));
                        })?;
                        let retry_safe = rename_retry_safe(&entries, &result);
                        notify(Event::Renamed(
                            entries
                                .iter()
                                .zip(&result.actual_paths)
                                .filter(|(entry, actual)| {
                                    entry.source().as_os_str() != actual.as_os_str()
                                })
                                .map(|(entry, actual)| (entry.source().to_owned(), actual.clone()))
                                .collect(),
                        ));
                        for (index, error) in result.errors {
                            report(&result.actual_paths[index], error);
                        }
                        if retry_safe {
                            let retry: Vec<_> = entries.into_iter().zip(result.completed)
                                .filter_map(|(entry, completed)| (!completed).then_some(entry)).collect();
                            if !retry.is_empty() {
                                notify(Event::Retry(Box::new(Job::Rename(retry))));
                            }
                        } else {
                            log("Откат завершился частично. Фактические пути указаны в очереди и журнале.".to_owned());
                        }
                    }
                    Job::Convert {
                        files,
                        source,
                        target,
                        family,
                        folder,
                        sample,
                    } => {
                        let craft = Craft::application()?;
                        let options = Convert {
                            target: &target,
                            source: source.as_deref(),
                            family,
                            folder: &folder,
                            sample,
                        };
                        let total = files.len();
                        let mut retry = Vec::new();
                        for (index, (path, mut progress)) in files.into_iter().enumerate() {
                            if sample && index != 0 {
                                break;
                            }
                            if stop() {
                                retry.push((path, progress));
                                continue;
                            }
                            log(format!(
                                "Конвертация {}/{} — {}",
                                index + 1,
                                total,
                                path.display()
                            ));
                            if let Err(error) = craft.resume_conversion(
                                &path,
                                &options,
                                &mut progress,
                                &stop,
                                |output| notify(Event::Output { output, add_to_queue: true }),
                            ) {
                                report(&path, error);
                                retry.push((path, progress));
                            }
                        }
                        if !retry.is_empty() {
                            notify(Event::Retry(Box::new(Job::Convert {
                                files: retry,
                                source,
                                target,
                                family,
                                folder,
                                sample,
                            })));
                        }
                    }
                    Job::Merge {
                        files,
                        target,
                        format,
                        pages,
                        revisions,
                    } => {
                        let craft = Craft::application()?;
                        log(format!("Объединение {} документов", files.len()));
                        match craft.merge_with_revisions(&files, &target, format, &pages, revisions.as_deref(), &stop) {
                            Ok(output) => notify(Event::Output { output, add_to_queue: false }),
                            Err(error) => {
                                let retry = error.kind() != io::ErrorKind::InvalidData;
                                report(&target, error);
                                if retry {
                                    notify(Event::Retry(Box::new(Job::Merge { files, target, format, pages, revisions })));
                                }
                            }
                        }
                    }
                    Job::Compress {
                        files,
                        folder,
                        quality,
                        method,
                        replace,
                    } => {
                        let craft = Craft::application()?;
                        let total = files.len();
                        let mut retry = Vec::new();
                        for (index, path) in files.into_iter().enumerate() {
                            if stop() {
                                retry.push(path);
                                continue;
                            }
                            log(format!(
                                "Сжатие {}/{} — {}",
                                index + 1,
                                total,
                                path.display()
                            ));
                            match craft.compress(&path, &folder, quality, method, replace, &stop) {
                                Ok(result) => {
                                    log(format!("{} → {} Б", result.before, result.after));
                                    if let Some(path) = result.output {
                                        notify(Event::Output { output: Output {
                                            path,
                                            warnings: result.warnings,
                                        }, add_to_queue: !replace });
                                    } else {
                                        for warning in result.warnings {
                                            log(warning);
                                        }
                                    }
                                }
                                Err(error) => {
                                    report(&path, error);
                                    retry.push(path);
                                }
                            }
                        }
                        if !retry.is_empty() {
                            notify(Event::Retry(Box::new(Job::Compress { files: retry, folder, quality, method, replace })));
                        }
                    }
                    Job::Engines => {
                        let craft = Craft::application()?;
                        for engine in Engine::ALL {
                            if stop() {
                                break;
                            }
                            log(format!("Подготовка {}", engine.name()));
                            match craft.ensure(engine, &stop) {
                                Ok(path) => log(path.display().to_string()),
                                Err(error) if error.kind() != io::ErrorKind::Interrupted => {
                                    log(error.to_string())
                                }
                                Err(_) => break,
                            }
                        }
                    }
                    Job::CheckUpdate { quiet } => {
                        match updates::check(
                            env!("CARGO_PKG_VERSION"),
                            &std::env::temp_dir(),
                            &stop,
                        )? {
                            Some(release) => notify(Event::Update(release)),
                            None if !quiet => {
                                log("Установлена актуальная версия Мультифоры".to_owned())
                            }
                            None => {}
                        }
                    }
                    Job::DownloadUpdate(release) => {
                        log(format!("Загрузка обновления {}", release.tag()));
                        let installer = updates::prepare_installer(
                            &release,
                            env!("CARGO_PKG_VERSION"),
                            &std::env::current_exe()?,
                            &std::env::temp_dir(),
                            &stop,
                        )?;
                        notify(Event::Installer(installer));
                    }
                }
                Ok::<(), io::Error>(())
            })();
            if let Err(error) = result {
                failed.set(true);
                if error.kind() != io::ErrorKind::Interrupted { log(error.to_string()); }
            }
            log(if stop() {
                "Операция отменена"
            } else if failed.get() {
                "Операция завершена с ошибками"
            } else {
                "Операция завершена"
            }
            .to_owned());
            if eligible_for_clear && !failed.get() && !stop() {
                notify(Event::Succeeded);
            }
            notify(Event::Done);
        })?;
    Ok(Active {
        receiver,
        cancelled,
    })
}

pub(super) struct Thumbnail {
    pub document: usize,
    pub page: usize,
    pub image: image::RgbImage,
}

pub(super) struct ThumbnailLoad {
    pub receiver: Receiver<io::Result<Thumbnail>>,
    cancelled: Arc<AtomicBool>,
    worker: thread::JoinHandle<()>,
}

impl ThumbnailLoad {
    pub fn stop(self) -> thread::JoinHandle<()> {
        self.cancelled.store(true, Ordering::Relaxed);
        self.worker
    }
}

pub(super) fn load_thumbnails(files: Vec<PathBuf>) -> io::Result<ThumbnailLoad> {
    let (sender, receiver) = mpsc::sync_channel(8);
    let cancelled = Arc::new(AtomicBool::new(false));
    let flag = cancelled.clone();
    let worker = thread::Builder::new()
        .name("multifora-thumbnails".to_owned())
        .spawn(move || {
            let result = (|| {
                let craft = Craft::application()?;
                let workspace = std::env::temp_dir();
                let stop = || flag.load(Ordering::Relaxed);
                for (document, path) in files.iter().enumerate() {
                    if stop() {
                        break;
                    }
                    craft
                        .visit_thumbnails(path, &workspace, &stop, |page, image| {
                            sender
                                .send(Ok(Thumbnail {
                                    document,
                                    page,
                                    image,
                                }))
                                .map_err(|_| io::Error::from(io::ErrorKind::Interrupted))
                        })
                        .map_err(|error| {
                            io::Error::new(error.kind(), format!("{} — {error}", path.display()))
                        })?;
                }
                Ok::<_, io::Error>(())
            })();
            if let Err(error) = result
                && error.kind() != io::ErrorKind::Interrupted
            {
                let _ = sender.send(Err(error));
            }
        })?;
    Ok(ThumbnailLoad {
        receiver,
        cancelled,
        worker,
    })
}

fn rename_retry_safe(entries: &[Entry], outcome: &rename::Outcome) -> bool {
    entries
        .iter()
        .zip(&outcome.actual_paths)
        .zip(&outcome.completed)
        .all(|((entry, actual), &completed)| {
            completed || entry.source().as_os_str() == actual.as_os_str()
        })
}

pub(super) fn plan(files: &[PathBuf], rule: &Rule) -> io::Result<Vec<Entry>> {
    let today = Local::now().date_naive();
    let mut names = Vec::new();
    for (index, path) in files.iter().enumerate() {
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                io::Error::other(format!("Имя «{}» недоступно как текст", path.display()))
            })?;
        let metadata = if let Rule::Template(template) = rule {
            rename::metadata::for_template(path, template)?
        } else {
            BTreeMap::new()
        };
        names.push(rule.render(filename, index, today, &metadata)?);
    }
    rename::plan(files, &names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};

    #[test]
    fn rename_retry_processes_only_the_failed_entry_using_the_original_plan() {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("build")
            .join(uuid::Uuid::new_v4().simple().to_string());
        fs::create_dir_all(&workspace).unwrap();
        let first = workspace.join("первый.txt");
        let second = workspace.join("второй.txt");
        let occupied = workspace.join("занято.txt");
        let published = workspace.join("готово.txt");
        fs::write(&first, "one").unwrap();
        fs::write(&second, "two").unwrap();
        let entries = rename::plan(
            &[first, second.clone()],
            &["готово.txt".into(), "занято.txt".into()],
        )
        .unwrap();
        fs::write(&occupied, "existing file").unwrap();
        let active = start(Job::Rename(entries)).unwrap();
        let mut retry = None;
        loop {
            match active
                .receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
            {
                Event::Retry(job) => retry = Some(job),
                Event::Succeeded => panic!("a partial failure must not clear the queue"),
                Event::Done => break,
                _ => {}
            }
        }
        let job = retry.expect("failed paths should be retryable");
        match job.as_ref() {
            Job::Rename(entries) => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].source(), second);
                assert_eq!(entries[0].destination(), occupied);
            }
            _ => panic!("unexpected retry operation"),
        }
        assert_eq!(fs::read_to_string(&occupied).unwrap(), "existing file");
        fs::remove_file(&occupied).unwrap();
        let active = start(*job).unwrap();
        let mut completed = false;
        loop {
            match active
                .receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
            {
                Event::Succeeded => completed = true,
                Event::Done => break,
                _ => {}
            }
        }
        assert!(completed);
        assert_eq!(fs::read_to_string(published).unwrap(), "one");
        assert_eq!(fs::read_to_string(occupied).unwrap(), "two");
        fs::remove_dir_all(workspace).unwrap();
    }
}
