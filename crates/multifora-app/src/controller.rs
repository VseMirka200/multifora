//! Контроллер принадлежит потоку интерфейса. Фоновые задачи получают неизменяемые
//! снимки запросов, а контроллер применяет их результаты в потоке интерфейса.
use std::{
    collections::{HashSet, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

use multifora_core::{
    files::OperationFile,
    formats::{
        extension, known_extensions, route_for_path, supports_merge, Category, CompressionKind,
        Format,
    },
    merge::{plan_merge, MergePlan, PageIndex},
    operations::{
        CompressionRequest, ConversionOutputMode, ConversionRequest, ImageOutputMode,
        OperationRequest, OperationResult, Outcome,
    },
    queue::QueueId,
    settings::{normalize_settings, SavedSettings},
};
use multifora_platform::{
    craft::{run_craft, CraftBridge, EngineInstaller, EngineLocator, InstallingRunner},
    journal::Journal,
    metadata::{file_stamp, read_file_item},
    paths::{absolute_path, normalized_path_key},
    profile::Profile,
    profile_backup::backup_initial_profile,
    rename::RenameUndo,
    settings_store::{initialize_settings_path, read_settings, write_settings},
    worker::{
        issue, run_rename, run_rename_undo, start_operation, start_scan, OperationEvent, ScanEvent,
        ScanReport, ScanRequest, Worker,
    },
};
use serde_json::{Map, Value};

use crate::queue::{Page, Queue, Sort, SortColumn};

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

#[derive(Debug, Clone)]
pub struct Resources {
    pub root: PathBuf,
    pub engine_cache: PathBuf,
}

impl Resources {
    pub fn discover(profile: &Profile) -> io::Result<Self> {
        let executable = std::env::current_exe()?;
        let installed = executable
            .parent()
            .ok_or_else(|| invalid("Нет каталога приложения"))?;
        let development = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = [installed.to_owned(), development]
            .into_iter()
            .find(|path| path.join("engines/releases.json").is_file())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "Не найдены ресурсы Multifora (engines/releases.json)",
                )
            })?;
        let local = std::env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| profile.home().join("AppData/Local"));
        Ok(Self {
            root: absolute_path(&root)?,
            engine_cache: local.join("Multifora/engines"),
        })
    }

    pub fn installer(&self) -> io::Result<EngineInstaller> {
        EngineInstaller::new(
            EngineLocator::new(self.root.join("engines"), self.engine_cache.clone())?,
            self.root.join("licenses/craft"),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderMode {
    Folder,
    Contents,
    SkipFolders,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ImportSummary {
    pub added: usize,
    pub duplicates: usize,
    pub unsupported: usize,
    pub unavailable: usize,
    pub cancelled: bool,
}
impl ImportSummary {
    pub fn text(self) -> String {
        format!(
            "Добавлено {} · Уже в очереди {} · Неподдерживаемых {} · Недоступных {}{}",
            self.added,
            self.duplicates,
            self.unsupported,
            self.unavailable,
            if self.cancelled {
                " · Отменено"
            } else {
                ""
            }
        )
    }
}

struct ImportJob {
    worker: Worker<ScanEvent>,
    summary: ImportSummary,
}
struct ActiveOperation {
    worker: Worker<OperationEvent>,
    preparation_status: Receiver<String>,
    request: Option<OperationRequest>,
    errors: Vec<String>,
}

pub struct PreparedOperation {
    pub request: OperationRequest,
    pub files: Vec<OperationFile>,
    pub hidden_checked: usize,
}

impl PreparedOperation {
    pub fn changes_sources(&self) -> bool {
        match &self.request {
            OperationRequest::Rename(_) => true,
            OperationRequest::Compress(req) => match req.compression_type {
                CompressionKind::Pdf => req.replace_pdf,
                CompressionKind::Image => req.image_output_mode == ImageOutputMode::Replace,
            },
            _ => false,
        }
    }
}

pub struct Controller {
    pub queue: Queue,
    pub settings: SavedSettings,
    pub profile: Profile,
    pub resources: Resources,
    pub status: String,
    pub progress: Option<u8>,
    pub last_result: Option<OperationResult>,
    pub last_request: Option<OperationRequest>,
    pub last_import: Option<ImportSummary>,
    pub profile_error: Option<String>,
    pub journal: Option<Journal>,
    successful_completion_status: Option<String>,
    original_settings: Map<String, Value>,
    settings_path: PathBuf,
    scan: Option<ImportJob>,
    pending_imports: VecDeque<(Vec<PathBuf>, FolderMode)>,
    operation: Option<ActiveOperation>,
    rename_undo: RenameUndo,
}

impl Controller {
    pub fn open(profile: Profile, resources: Resources) -> io::Result<Self> {
        backup_initial_profile(&profile)?;
        let mut startup_warnings = Vec::new();
        let settings_path = initialize_settings_path(&profile, |path, error| {
            startup_warnings.push(format!("{}: {error}", path.display()));
        })?;
        let (original_settings, profile_error) = match read_settings(&settings_path) {
            Ok(data) => (data.unwrap_or_default(), None),
            Err(error) => (Map::new(), Some(format!("Не удалось прочитать настройки: {error}. Исходный профиль не будет перезаписан."))),
        };
        let settings = normalize_settings(&original_settings);
        let mut queue = Queue::default();
        queue.filter.page = Page::from_saved(&settings.operations_tab_label);
        queue.sort = settings
            .sort_column
            .and_then(SortColumn::from_index)
            .map(|column| Sort {
                column,
                descending: settings.sort_descending,
            });
        let journal = Journal::open(&profile, 2000)
            .map_err(|error| {
                startup_warnings.push(format!("Журнал недоступен: {error}"));
                error
            })
            .ok();
        let status = profile_error
            .clone()
            .or_else(|| startup_warnings.last().cloned())
            .unwrap_or_default();
        let this = Self {
            queue,
            settings,
            profile,
            resources,
            status,
            progress: None,
            last_result: None,
            last_request: None,
            last_import: None,
            profile_error,
            journal,
            successful_completion_status: None,
            original_settings,
            settings_path,
            scan: None,
            pending_imports: VecDeque::new(),
            operation: None,
            rename_undo: RenameUndo::default(),
        };
        this.log("Запуск Мультифоры", "INFO");
        for warning in startup_warnings {
            this.log(&warning, "WARNING");
        }
        if let Some(error) = &this.profile_error {
            this.log(error, "ERROR");
        }
        Ok(this)
    }

    pub fn log(&self, message: &str, level: &str) {
        if let Some(journal) = &self.journal {
            let _ = journal.log(message, level);
        }
    }

    pub fn save_settings(&mut self) -> io::Result<()> {
        if self.profile_error.is_some() {
            return Err(invalid(
                "Исходный профиль повреждён; сохранение заблокировано во избежание потери данных",
            ));
        }
        self.settings.operations_tab_label = self.queue.filter.page.id().into();
        self.settings.operations_tab_index = None;
        self.settings.sort_column = self.queue.sort.map(|sort| sort.column.index());
        self.settings.sort_descending = self.queue.sort.is_some_and(|sort| sort.descending);
        let data = self.settings.profile_json(&self.original_settings);
        write_settings(&self.settings_path, &data)?;
        self.original_settings = data;
        Ok(())
    }

    pub fn busy(&self) -> bool {
        self.scan.is_some() || self.operation.is_some()
    }
    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }
    pub fn operating(&self) -> bool {
        self.operation.is_some()
    }
    pub fn block_reason(&self) -> Option<&'static str> {
        if self.scanning() {
            Some("Дождитесь завершения чтения метаданных файлов")
        } else if self.operating() {
            Some("Дождитесь завершения текущей операции")
        } else {
            None
        }
    }

    pub fn import(&mut self, paths: Vec<PathBuf>, mode: FolderMode) -> io::Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        if self.busy() {
            self.pending_imports.push_back((paths, mode));
            self.status = "Новый набор файлов поставлен в очередь добавления.".into();
            return Ok(());
        }
        let mut summary = ImportSummary::default();
        let classified = paths
            .into_iter()
            .map(|path| {
                let directory = path.is_dir();
                (path, directory)
            })
            .collect::<Vec<_>>();
        let mut existing = self.queue.keys().clone();
        let request = if mode == FolderMode::Contents {
            ScanRequest::Contents {
                entries: classified,
                existing,
            }
        } else {
            let extensions = known_extensions();
            let mut candidates = Vec::new();
            for (path, directory) in classified {
                if directory && mode != FolderMode::Folder {
                    continue;
                }
                let key = match normalized_path_key(&path) {
                    Ok(key) => key,
                    Err(error) => {
                        summary.unavailable += 1;
                        self.log(&format!("{}: {error}", path.display()), "WARNING");
                        continue;
                    }
                };
                if existing.contains(&key) {
                    summary.duplicates += 1;
                    continue;
                }
                if !directory
                    && !extension(&path)
                        .is_some_and(|ext| extensions.contains(ext.to_ascii_lowercase().as_str()))
                {
                    summary.unsupported += 1;
                    continue;
                }
                existing.insert(key);
                candidates.push(path);
            }
            if candidates.is_empty() {
                self.status = summary.text();
                self.last_import = Some(summary);
                return Ok(());
            }
            ScanRequest::Paths(candidates)
        };
        let worker = start_scan(request, 128)?;
        self.status = "Чтение метаданных файлов".into();
        self.scan = Some(ImportJob { worker, summary });
        Ok(())
    }

    fn finish_import(&mut self, report: Option<ScanReport>) {
        let Some(mut job) = self.scan.take() else {
            return;
        };
        if let Some(report) = report {
            job.summary.duplicates += report.duplicates;
            job.summary.unsupported += report.unsupported_paths.len();
            job.summary.unavailable += report.errors.len();
            job.summary.cancelled = report.cancelled;
            for (path, error) in report.errors {
                self.log(
                    &format!("Не удалось добавить {}: {error}", path.display()),
                    "WARNING",
                );
            }
        } else {
            job.summary.cancelled = job.worker.cancellation.is_cancelled();
            if !job.summary.cancelled {
                job.summary.unavailable += 1;
                self.log("Поток чтения метаданных завершился без отчёта", "ERROR");
            }
        }
        if job.worker.join().is_err() {
            self.log("Ошибка фонового потока чтения", "ERROR");
        }
        self.queue.apply_sort();
        let summary = job.summary.text();
        self.log(&summary, "INFO");
        self.status = if job.summary.duplicates > 0
            || job.summary.unsupported > 0
            || job.summary.unavailable > 0
            || job.summary.cancelled
        {
            summary
        } else {
            String::new()
        };
        self.last_import = Some(job.summary);
    }

    fn poll_import(&mut self) {
        // Ограничиваем работу за кадр, чтобы большие очереди не блокировали интерфейс.
        for _ in 0..8 {
            let Some(job) = self.scan.as_mut() else {
                break;
            };
            match job.worker.events.try_recv() {
                Ok(ScanEvent::Batch(items)) => {
                    for item in items {
                        match self.queue.append(item) {
                            Ok(Some(_)) => job.summary.added += 1,
                            Ok(None) => job.summary.duplicates += 1,
                            Err(_) => job.summary.unavailable += 1,
                        }
                    }
                    self.status = format!("Прочитаны метаданные: {} файлов", job.summary.added);
                }
                Ok(ScanEvent::Finished(report)) => {
                    self.finish_import(Some(report));
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.finish_import(None);
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
    }

    /// Проверяет запрос конвертации и фиксирует выбранные файлы.
    pub fn prepare_conversion(&self, req: ConversionRequest) -> io::Result<PreparedOperation> {
        if req.output_mode == ConversionOutputMode::Ask {
            return Err(invalid("Выберите способ сохранения результатов"));
        }
        if req.output_mode == ConversionOutputMode::Custom && req.output_dir.as_os_str().is_empty()
        {
            return Err(invalid("Выберите папку сохранения"));
        }
        let (ids, hidden_checked) = self.queue.selected_ids(true, true);
        let files = ids
            .into_iter()
            .filter_map(|id| self.queue.row(id))
            .filter(|row| {
                req.source_format
                    .is_none_or(|format| format.matches_path(&row.item.path))
                    && route_for_path(&row.item.path, req.target_format, Some(req.conversion_type))
                        .is_some()
            })
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        if files.is_empty() {
            return Err(invalid("Нет подходящих файлов для конвертации"));
        }
        Ok(PreparedOperation {
            request: OperationRequest::Convert(req),
            files,
            hidden_checked,
        })
    }

    /// Проверяет запрос сжатия и фиксирует выбранные файлы.
    pub fn prepare_compression(&self, req: CompressionRequest) -> io::Result<PreparedOperation> {
        if req.compression_type == CompressionKind::Image
            && req.image_output_mode == ImageOutputMode::Custom
            && req.image_output_dir.as_os_str().is_empty()
        {
            return Err(invalid("Выберите папку сохранения"));
        }
        let (ids, hidden_checked) = self.queue.selected_ids(true, true);
        let files = ids
            .into_iter()
            .filter_map(|id| self.queue.row(id))
            .filter(|row| req.compression_type.supports(&row.item.path))
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        if files.is_empty() {
            return Err(invalid("Нет подходящих файлов для сжатия"));
        }
        Ok(PreparedOperation {
            request: OperationRequest::Compress(req),
            files,
            hidden_checked,
        })
    }

    pub fn merge_plan(
        &self,
        order: &[PageIndex],
    ) -> io::Result<(MergePlan, Vec<OperationFile>, usize)> {
        let (ids, hidden_checked) = self.queue.selected_ids(true, true);
        let files = ids
            .into_iter()
            .filter_map(|id| self.queue.row(id))
            .filter(|row| supports_merge(&row.item.path))
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        let paths = files
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>();
        let stamps = paths
            .iter()
            .map(|path| file_stamp(path))
            .collect::<io::Result<Vec<_>>>()?;
        let plan = plan_merge(&paths, order, &stamps)
            .ok_or_else(|| invalid("Выберите не менее двух документов PDF или DOCX"))?;
        Ok((plan, files, hidden_checked))
    }

    pub fn compatible_targets(&self, category: Category, source: Option<Format>) -> Vec<Format> {
        if let Some(source) = source {
            return category.compatible_targets(source);
        }
        let files = self.queue.selected_files(false, true);
        category
            .targets()
            .iter()
            .copied()
            .filter(|target| {
                if files.is_empty() {
                    return true;
                }
                files
                    .iter()
                    .any(|file| route_for_path(&file.path, *target, Some(category)).is_some())
            })
            .collect()
    }

    /// Запускает операцию после того, как интерфейс подтвердил неизменяемый запрос.
    pub fn start(&mut self, prepared: PreparedOperation) -> io::Result<()> {
        if let Some(reason) = self.block_reason() {
            return Err(invalid(reason));
        }
        if prepared.files.is_empty() {
            return Err(invalid("Нет файлов для обработки"));
        }
        let PreparedOperation { request, files, .. } = prepared;
        let worker_request = request.clone();
        let resources = self.resources.clone();
        let (send, preparation_status) = mpsc::channel();
        let worker = start_operation(move |cancel, emit| {
            if let OperationRequest::Rename(request) = &worker_request {
                return run_rename(request, &files, cancel, emit);
            }
            let installer = match resources.installer() {
                Ok(installer) => installer,
                Err(error) => {
                    return OperationResult {
                        errors: vec![issue(None, error.to_string(), Some(error.kind()))],
                        ..OperationResult::default()
                    };
                }
            };
            let runner = InstallingRunner::new(installer, move |status| {
                let _ = send.send(status);
            });
            run_craft(
                &mut CraftBridge::new(runner),
                &worker_request,
                &files,
                cancel,
                emit,
            )
        })?;
        self.status = "Подготовка операции".into();
        self.progress = Some(0);
        self.last_request = Some(request.clone());
        self.last_result = None;
        self.operation = Some(ActiveOperation {
            worker,
            preparation_status,
            request: Some(request),
            errors: Vec::new(),
        });
        Ok(())
    }

    pub fn manual_rename(&mut self, id: QueueId, name: &str) -> io::Result<()> {
        if let Some(reason) = self.block_reason() {
            return Err(invalid(reason));
        }
        let (warnings, undo) =
            crate::file_commands::manual_rename_recorded(&mut self.queue, id, name)?;
        for warning in warnings {
            self.log(&warning, "WARNING");
        }
        if !undo.is_empty() {
            self.rename_undo = undo;
            self.status = "Переименовано".into();
            self.log(&self.status, "INFO");
        }
        Ok(())
    }

    pub fn can_undo_rename(&self) -> bool {
        !self.busy() && !self.rename_undo.is_empty()
    }

    pub fn undo_rename(&mut self) -> io::Result<()> {
        if let Some(reason) = self.block_reason() {
            return Err(invalid(reason));
        }
        if self.rename_undo.is_empty() {
            return Err(invalid("Нет переименования для отката"));
        }
        let undo = self.rename_undo.clone();
        let (_, preparation_status) = mpsc::channel();
        let worker = start_operation(move |cancel, emit| run_rename_undo(&undo, cancel, emit))?;
        self.status = "Подготовка отката переименования".into();
        self.progress = Some(0);
        self.last_request = None;
        self.last_result = None;
        self.operation = Some(ActiveOperation {
            worker,
            preparation_status,
            request: None,
            errors: Vec::new(),
        });
        Ok(())
    }

    pub fn cancel(&mut self) {
        if let Some(job) = &self.scan {
            job.worker.cancellation.cancel();
        }
        if let Some(job) = &self.operation {
            job.worker.cancellation.cancel();
        }
        if self.busy() {
            self.status = "Отмена операции".into();
        }
    }

    pub fn request_close(&mut self) -> bool {
        self.pending_imports.clear();
        if self.busy() {
            self.cancel();
            false
        } else {
            true
        }
    }

    pub fn status_for_footer(&self) -> &str {
        if self.successful_completion_status.as_deref() == Some(self.status.as_str()) {
            ""
        } else {
            &self.status
        }
    }

    fn finish_operation(&mut self, mut result: OperationResult) {
        let Some(job) = self.operation.take() else {
            return;
        };
        if job.worker.join().is_err() {
            result.errors.push(issue(
                None,
                "Фоновый поток завершился аварийно".into(),
                None,
            ));
        }
        if result.errors.is_empty() {
            result.errors.extend(
                job.errors
                    .iter()
                    .map(|message| issue(None, message.clone(), None)),
            );
        }
        let outcome = result.outcome();
        let (status, level) = match outcome {
            Outcome::Success => ("успешно завершена", "INFO"),
            Outcome::Warning => ("завершена с предупреждениями", "WARNING"),
            Outcome::Partial => ("часть файлов не обработана", "WARNING"),
            Outcome::Failed => ("не выполнена", "ERROR"),
            Outcome::Cancelled => ("отменена", "INFO"),
        };
        let name = match job.request.as_ref() {
            Some(OperationRequest::Rename(_)) => "Переименование",
            Some(OperationRequest::Convert(_)) => "Конвертация",
            Some(OperationRequest::Compress(_)) => "Сжатие",
            Some(OperationRequest::Merge(_)) => "Объединение",
            None => "Откат переименования",
        };
        let summary = format!("Операция «{name}»: {status}. Новых файлов: {}, обновлено: {}, ошибок: {}, предупреждений: {}.",
            result.new_files.len(), result.updated_files.len(), result.errors.len(), result.warnings.len());
        self.log(&summary, level);
        for (issues, level) in [(&result.errors, "ERROR"), (&result.warnings, "WARNING")] {
            for error in issues {
                let name = error.name.as_deref().unwrap_or("");
                if level == "ERROR" && name.is_empty() && job.errors.contains(&error.message) {
                    continue;
                }
                self.log(
                    &if name.is_empty() {
                        error.message.clone()
                    } else {
                        format!("{name}: {}", error.message)
                    },
                    level,
                );
            }
        }
        let undo = job.request.is_none();
        if undo {
            self.rename_undo.apply_result(&result);
        }
        let merge = matches!(&job.request, Some(OperationRequest::Merge(_)));
        let sample = matches!(&job.request, Some(OperationRequest::Convert(req)) if req.sample);
        let clear = outcome == Outcome::Success
            && !merge
            && !sample
            && self.settings.auto_clear_enabled
            && job.request.as_ref().is_some_and(|request| {
                self.settings.auto_clear_by_operation.get(request.kind())
                    == Some(&Value::Bool(true))
            });
        if clear {
            self.queue.clear();
            self.status = "Операция завершена. Список очищен, файлы на диске сохранены.".into();
        } else {
            for message in self.queue.apply_result(&result, !merge) {
                self.log(&message, "WARNING");
            }
            self.status = if undo {
                result.errors.first().map_or_else(
                    || match outcome {
                        Outcome::Success => "Исходные имена восстановлены".into(),
                        _ => summary,
                    },
                    |error| format!("Откат: {}", error.message),
                )
            } else {
                summary
            };
        }
        self.successful_completion_status =
            (outcome == Outcome::Success && !clear && !undo).then(|| self.status.clone());
        self.progress = None;
        self.last_result = Some(result);
        self.last_request = job.request;
    }

    fn poll_operation(&mut self) {
        for _ in 0..128 {
            let Some(job) = self.operation.as_mut() else {
                break;
            };
            while let Ok(status) = job.preparation_status.try_recv() {
                self.status = status;
            }
            match job.worker.events.try_recv() {
                Ok(OperationEvent::Progress(value)) => self.progress = Some(value),
                Ok(OperationEvent::Status(value)) => self.status = value,
                Ok(OperationEvent::RenameRecorded(undo)) => self.rename_undo = undo,
                Ok(OperationEvent::Error(message)) => {
                    job.errors.push(message.clone());
                    self.log(&format!("Критическая ошибка операции: {message}"), "ERROR");
                }
                Ok(OperationEvent::Finished(result)) => {
                    self.finish_operation(result);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.finish_operation(OperationResult {
                        errors: vec![issue(None, "Поток завершился без результата".into(), None)],
                        ..OperationResult::default()
                    });
                    break;
                }
            }
        }
    }

    /// Принимает события фоновых задач и обновляет состояние интерфейса.
    pub fn poll(&mut self) {
        self.poll_import();
        self.poll_operation();
        if !self.busy() {
            if let Some((paths, mode)) = self.pending_imports.pop_front() {
                if let Err(error) = self.import(paths, mode) {
                    self.status = error.to_string();
                    self.log(&self.status, "ERROR");
                }
            }
        }
    }

    /// Восстанавливает запрос повторной попытки по последнему результату.
    pub fn retry(&self) -> io::Result<PreparedOperation> {
        let mut request = self
            .last_request
            .clone()
            .ok_or_else(|| invalid("Нет предыдущей операции"))?;
        let result = self
            .last_result
            .as_ref()
            .ok_or_else(|| invalid("Нет результатов операции"))?;
        if matches!(&request, OperationRequest::Merge(_)) {
            return Err(invalid("Повтор объединения недоступен"));
        }
        let mut paths = Vec::new();
        let mut seen = HashSet::new();
        let mut exports = Vec::new();
        for error in &result.errors {
            if error.retryable == Some(false) {
                continue;
            }
            if let Some(path) = &error.path {
                if seen.insert(normalized_path_key(path)?) {
                    paths.push(path.clone());
                }
            }
            if let Some(progress) = &error.page_export {
                exports.push(progress.clone());
            }
        }
        match &mut request {
            OperationRequest::Rename(req) => {
                *req = req.for_retry(&paths);
                paths = req.pairs.iter().map(|(path, _)| path.clone()).collect();
            }
            OperationRequest::Convert(req) => req.page_exports = exports,
            _ => {}
        }
        let files = paths
            .iter()
            .map(|path| read_file_item(path, true).map(|item| OperationFile::from(&item)))
            .collect::<io::Result<Vec<_>>>()?;
        if files.is_empty() {
            return Err(invalid("Нет файлов для повтора"));
        }
        Ok(PreparedOperation {
            request,
            files,
            hidden_checked: 0,
        })
    }

    pub fn refresh_missing(&mut self) -> usize {
        if self.busy() {
            0
        } else {
            self.queue.remove_missing_files()
        }
    }

    pub fn journal_text(&self) -> String {
        self.journal.as_ref().map(Journal::read).unwrap_or_default()
    }
    pub fn export_journal(&self, destination: &Path) -> io::Result<PathBuf> {
        self.journal
            .as_ref()
            .ok_or_else(|| invalid("Журнал недоступен"))?
            .export(destination)
    }
}

/// Предпросмотр использует исходную папку, режим вывода и выбранный формат.
/// Строки вне области операции сохраняют исходные значения.
pub fn refresh_conversion_preview(queue: &mut Queue, req: &ConversionRequest) {
    queue.reset_previews();
    let (ids, _) = queue.selected_ids(true, true);
    for id in ids {
        let row = queue
            .row_mut(id)
            .expect("selection references a current row");
        if route_for_path(&row.item.path, req.target_format, Some(req.conversion_type)).is_some()
            && req
                .source_format
                .is_none_or(|format| format.matches_path(&row.item.path))
        {
            row.preview.conversion_target = Some(req.target_format);
            row.preview.folder = if req.output_mode == ConversionOutputMode::Ask {
                row.item.folder.clone()
            } else {
                req.output_mode.directory(&row.item.folder, &req.output_dir)
            };
        }
    }
}

pub fn refresh_compression_preview(queue: &mut Queue, req: &CompressionRequest) {
    queue.reset_previews();
    let (ids, _) = queue.selected_ids(true, true);
    for id in ids {
        let row = queue
            .row_mut(id)
            .expect("selection references a current row");
        if !req.compression_type.supports(&row.item.path) {
            continue;
        }
        row.preview.folder = match req.compression_type {
            CompressionKind::Image
                if req.image_output_mode == ImageOutputMode::Custom
                    && !req.image_output_dir.as_os_str().is_empty() =>
            {
                req.image_output_dir.clone()
            }
            CompressionKind::Pdf
                if !req.replace_pdf && !req.pdf_output_dir.as_os_str().is_empty() =>
            {
                req.pdf_output_dir.clone()
            }
            _ => row.item.folder.clone(),
        };
    }
}

/// Возвращает форматы выбранных строк без повторов, в порядке реестра.
pub fn source_formats(queue: &Queue, category: Category) -> Vec<Format> {
    let files = queue.selected_files(false, true);
    category
        .sources()
        .iter()
        .copied()
        .filter(|format| files.iter().any(|file| format.matches_path(&file.path)))
        .collect()
}

pub fn format_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "Б";
    for next in ["КБ", "МБ", "ГБ", "ТБ"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if unit == "Б" {
        format!("{bytes} {unit}")
    } else {
        format!("{value:.2} {unit}")
    }
}
