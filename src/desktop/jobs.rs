use chrono::Local;
use multifora::craft::{
    Convert, Craft, ExportProgress, Folder, MergeFormat, Output, PagePreview, PdfMethod,
};
use multifora::formats::{Engine, Family};
use multifora::rename::{self, Entry, Rule};
use multifora::updates;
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
    },
    Compress {
        files: Vec<PathBuf>,
        folder: Folder,
        quality: u8,
        method: PdfMethod,
        replace: bool,
    },
    Engines,
    Preview {
        source: PathBuf,
        page: usize,
    },
    CheckUpdate {
        quiet: bool,
    },
    DownloadUpdate(updates::Release),
}

pub(super) enum Event {
    Log(String),
    Output(Output),
    Renamed(Vec<(PathBuf, PathBuf)>),
    Retry(Box<Job>),
    Preview(PagePreview),
    Update(updates::Release),
    Installer(updates::Installer),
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
            let report = |path: &Path, error: io::Error| {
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
                        for (index, error) in result.errors {
                            report(entries[index].source(), error);
                        }
                        notify(Event::Renamed(
                            entries
                                .iter()
                                .zip(result.actual_paths)
                                .filter(|(entry, actual)| {
                                    entry.source().as_os_str() != actual.as_os_str()
                                })
                                .map(|(entry, actual)| (entry.source().to_owned(), actual))
                                .collect(),
                        ));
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
                                |output| notify(Event::Output(output)),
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
                    } => {
                        let craft = Craft::application()?;
                        log(format!("Объединение {} документов", files.len()));
                        notify(Event::Output(
                            craft.merge(&files, &target, format, &pages, &stop)?,
                        ));
                    }
                    Job::Compress {
                        files,
                        folder,
                        quality,
                        method,
                        replace,
                    } => {
                        let craft = Craft::application()?;
                        for (index, path) in files.iter().enumerate() {
                            if stop() {
                                break;
                            }
                            log(format!(
                                "Сжатие {}/{} — {}",
                                index + 1,
                                files.len(),
                                path.display()
                            ));
                            match craft.compress(path, &folder, quality, method, replace, &stop) {
                                Ok(result) => {
                                    log(format!("{} → {} Б", result.before, result.after));
                                    if let Some(path) = result.output {
                                        notify(Event::Output(Output {
                                            path,
                                            warnings: result.warnings,
                                        }));
                                    } else {
                                        for warning in result.warnings {
                                            log(warning);
                                        }
                                    }
                                }
                                Err(error) => report(path, error),
                            }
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
                    Job::Preview { source, page } => {
                        let craft = Craft::application()?;
                        let workspace = std::env::temp_dir();
                        match craft.preview_page(&source, page, &workspace, &stop) {
                            Ok(image) => notify(Event::Preview(image)),
                            Err(error) => report(&source, error),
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
            if let Err(error) = result
                && error.kind() != io::ErrorKind::Interrupted
            {
                log(error.to_string());
            }
            log(if stop() {
                "Операция отменена"
            } else {
                "Операция завершена"
            }
            .to_owned());
            notify(Event::Done);
        })?;
    Ok(Active {
        receiver,
        cancelled,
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
