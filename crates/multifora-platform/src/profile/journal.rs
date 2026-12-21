//! Текстовый журнал с миграцией из lods, ограничением памяти и экспортом.
use crate::{
    filesystem::{move_without_overwriting, AtomicOutput},
    profile::Profile,
};
use jiff::ZonedDateTime;
use std::{
    collections::VecDeque,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub fn format_log_line_at(message: &str, level: &str, time: ZonedDateTime) -> String {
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
        let mut line = format_log_line_at(message, level, ZonedDateTime::now());
        let mut lines = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        line.push('\n');
        let result = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(line.as_bytes()));
        line.pop();
        lines.push_back(line);
        if self.max_lines != 0 && lines.len() > self.max_lines {
            lines.pop_front();
        }
        result
    }

    pub fn read(&self) -> String {
        match fs::read(&self.path) {
            Ok(data) => String::from_utf8_lossy(&data).trim().to_owned(),
            Err(_) => self
                .memory
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_owned(),
        }
    }

    /// Возвращает конец журнала с ограничением чтения по размеру.
    pub fn read_recent(&self) -> String {
        const LIMIT: u64 = 512 * 1024;
        let read = || -> io::Result<String> {
            let mut file = File::open(&self.path)?;
            let length = file.metadata()?.len();
            file.seek(SeekFrom::Start(length.saturating_sub(LIMIT)))?;
            let mut data = Vec::new();
            file.take(LIMIT).read_to_end(&mut data)?;
            let start = if length > LIMIT {
                data.iter()
                    .position(|&byte| byte == b'\n')
                    .map_or(0, |offset| offset + 1)
            } else {
                0
            };
            let text = String::from_utf8_lossy(&data[start..]);
            Ok(if length > LIMIT {
                format!(
                    "Показаны последние записи. Полный журнал доступен при экспорте.\n\n{}",
                    text.trim()
                )
            } else {
                text.trim().to_owned()
            })
        };
        read().unwrap_or_else(|_| {
            self.memory
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    pub fn suggested_export_name() -> String {
        format!(
            "multifora_logs_{}.txt",
            ZonedDateTime::now().strftime("%Y-%m-%d_%H-%M-%S")
        )
    }

    /// Экспортирует журнал после явного выбора пути вызывающей стороной.
    pub fn export(&self, path: &Path) -> io::Result<PathBuf> {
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
        let output = AtomicOutput::new(&target)?;
        let file = File::create(output.path())?;
        let mut writer = BufWriter::new(file);
        let mut length = 0_u64;
        let mut end = 0_u64;
        let mut append = |text: &str| -> io::Result<()> {
            let text = if length == 0 { text.trim_start() } else { text };
            if !text.trim_end().is_empty() {
                end = length + text.trim_end().len() as u64;
            }
            writer.write_all(text.as_bytes())?;
            length += text.len() as u64;
            Ok(())
        };
        if let Ok(file) = File::open(&self.path) {
            let mut reader = BufReader::new(file);
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line)? != 0 {
                append(&String::from_utf8_lossy(&line))?;
                line.clear();
            }
        } else {
            let memory = self.memory.lock().unwrap_or_else(|e| e.into_inner());
            for line in memory.iter() {
                append(line)?;
                append("\n")?;
            }
        }
        if end == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Нет логов для сохранения.",
            ));
        }
        writer.seek(SeekFrom::Start(end))?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        writer.get_ref().set_len(end + 1)?;
        drop(writer);
        output.publish(false)?;
        Ok(target)
    }
}
