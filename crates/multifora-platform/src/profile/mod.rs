//! Расположения файлов профиля, включая три прежних каталога.
pub mod backup;
pub mod journal;
pub mod settings_store;

use std::{
    io,
    path::{Path, PathBuf},
};

pub const SETTINGS_FILENAME: &str = "multifora_settings.json";
pub const LOG_FILENAME: &str = "multifora_logs.txt";

#[derive(Debug, Clone)]
pub struct Profile {
    home: PathBuf,
}

impl Profile {
    pub fn from_home(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    pub fn discover() -> io::Result<Self> {
        let home = if cfg!(windows) {
            std::env::var_os("USERPROFILE").or_else(|| {
                let mut drive = std::env::var_os("HOMEDRIVE")?;
                drive.push(std::env::var_os("HOMEPATH")?);
                Some(drive)
            })
        } else {
            std::env::var_os("HOME")
        };
        home.filter(|p| !p.is_empty())
            .map(Self::from_home)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "User profile not found"))
    }

    fn roaming(&self) -> PathBuf {
        self.home.join("AppData").join("Roaming")
    }
    pub fn directory(&self) -> PathBuf {
        self.roaming().join("Multifora")
    }
    pub fn settings_path(&self) -> PathBuf {
        self.directory().join(SETTINGS_FILENAME)
    }
    pub fn legacy_settings(&self) -> [PathBuf; 3] {
        let roaming = self.roaming();
        [
            roaming
                .join("python")
                .join("Multifora")
                .join(SETTINGS_FILENAME),
            roaming.join(SETTINGS_FILENAME),
            self.home
                .join("Documents")
                .join("Multifora")
                .join(SETTINGS_FILENAME),
        ]
    }
    pub fn journal_path(&self) -> PathBuf {
        self.directory().join("logs").join(LOG_FILENAME)
    }
    pub fn rename_recovery_directory(&self) -> PathBuf {
        self.directory().join("rename-recovery")
    }
    pub fn home(&self) -> &Path {
        &self.home
    }
}
