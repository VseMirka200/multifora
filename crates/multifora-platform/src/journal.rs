//! Текстовый журнал с миграцией из lods, ограничением памяти и экспортом.
use crate::{filesystem::move_without_overwriting, profile::Profile};
use jiff::Zoned;
use std::{
    collections::VecDeque,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub fn format_log_line_at(message: &str, level: &str, time: Zoned) -> String {
    format!(
        "[{}] [{level}] {message}",
        time.strftime("%Y-%m-%d %H:%M:%S")
    )
}

pub fn normalize_log_value(value: &str) -> String {
    value
        .replace(['\r', '\n'], " ")
        .trim()
        .chars()
        .take(120)
        .collect()
}

#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    max_lines: usize,
    memory: Mutex<VecDeque<String>>,
}

impl Journal {
    pub fn open(profile: &Profile, max_lines: usize) -> io::Result<Self> {
        let path = profile.journal_path();
        let directory = path.parent().expect("journal directory");
        let legacy = profile.directory().join("lods");
        if !directory.exists() && legacy.is_dir() {
            match move_without_overwriting(&legacy, directory) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        fs::create_dir_all(directory)?;
        Ok(Self {
            path,
            max_lines,
            memory: Mutex::new(VecDeque::new()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn log(&self, message: &str, level: &str) -> io::Result<()> {
        if message.is_empty() {
            return Ok(());
        }
        let line = format_log_line_at(message, level, Zoned::now());
        let mut lines = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        lines.push_back(line.clone());
        if self.max_lines != 0 && lines.len() > self.max_lines {
            lines.pop_front();
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        file.write_all(format!("{line}\n").as_bytes())
    }

    pub fn read(&self) -> String {
        match fs::read(&self.path) {
            Ok(data) => String::from_utf8_lossy(&data).trim().to_owned(),
            Err(_) => self
                .memory
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_owned(),
        }
    }

    pub fn suggested_export_name() -> String {
        format!(
            "multifora_logs_{}.txt",
            Zoned::now().strftime("%Y-%m-%d_%H-%M-%S")
        )
    }

    /// Экспортирует журнал после явного выбора пути вызывающей стороной.
    pub fn export(&self, path: &Path) -> io::Result<PathBuf> {
        let logs = self.read();
        if logs.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Нет логов для сохранения.",
            ));
        }
        let target = if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
        {
            path.to_owned()
        } else {
            let mut name = OsString::from(path.as_os_str());
            name.push(".txt");
            PathBuf::from(name)
        };
        fs::write(&target, format!("{logs}\n"))?;
        Ok(target)
    }
}
