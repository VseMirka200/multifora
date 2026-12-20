//! Контроллер принадлежит потоку интерфейса. Фоновые задачи получают неизменяемые
//! снимки запросов, а контроллер применяет их результаты в потоке интерфейса.
mod import;
mod operation;
mod resources;

use std::{
    cell::RefCell,
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
};

use multifora_core::{
    operations::{OperationRequest, OperationResult},
    settings::{normalize_settings, SavedSettings},
};
use multifora_platform::{
    filesystem::rename::RenameUndo,
    profile::{
        backup::backup_initial_profile,
        journal::Journal,
        settings_store::{initialize_settings_path, read_settings, write_settings},
        Profile,
    },
};
use serde_json::{Map, Value};

use crate::queue::{Page, Queue, Sort, SortColumn};

use import::ImportJob;
use operation::{ActiveOperation, EligibleRows};

pub use crate::preview::output::{
    refresh_compression_preview, refresh_conversion_preview, source_formats,
};
pub use crate::queue::format_size;
pub use import::{FolderMode, ImportSummary};
pub use operation::{ConfirmedOperation, PreparedOperation};
pub use resources::Resources;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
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
    eligible: RefCell<Option<EligibleRows>>,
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
        match multifora_platform::rename::recovery_reports(&profile.rename_recovery_directory()) {
            Ok(reports) => startup_warnings.extend(reports.iter().map(|path| format!(
                "Найден план прерванной файловой операции. Проверьте исходные, временные и конечные имена в {}",
                path.display()
            ))),
            Err(error) => startup_warnings.push(format!("Не удалось прочитать планы восстановления: {error}")),
        }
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
            eligible: RefCell::default(),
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

    pub fn cancel(&mut self) {
        if let Some(job) = &self.scan {
            job.worker.cancellation.cancel();
        }
        if let Some(job) = &self.operation {
            job.cancel();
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

    pub fn refresh_missing(&mut self) -> usize {
        if self.busy() {
            0
        } else {
            self.queue.remove_missing_files()
        }
    }

    pub fn journal_text(&self) -> String {
        self.journal
            .as_ref()
            .map(Journal::read_recent)
            .unwrap_or_default()
    }
    pub fn export_journal(&self, destination: &Path) -> io::Result<PathBuf> {
        self.journal
            .as_ref()
            .ok_or_else(|| invalid("Журнал недоступен"))?
            .export(destination)
    }
}
