//! Публикация готовых файлов через временные каталоги на целевом томе.

pub mod metadata;
pub mod paths;
pub mod rename;

mod native_move;
pub(crate) use native_move::remove_checked;

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
pub(crate) const MAX_TEMP_ATTEMPTS: usize = 1024;

pub(crate) fn temporary_sibling(folder: &Path) -> PathBuf {
    let counter = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    folder.join(format!(
        ".__multifora_{:08x}_{counter:016x}.tmp",
        std::process::id()
    ))
}

/// Проверяет существование записи, включая ссылку с отсутствующей целью.
pub fn lexists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Перемещает объект на том же томе без замены цели.
///
/// # Ошибки
///
/// Возвращает ошибку, если исходная запись отсутствует, цель занята
/// или файловая система не поддерживает такое перемещение.
pub fn move_without_overwriting(source: &Path, target: &Path) -> io::Result<()> {
    if source == target {
        fs::symlink_metadata(source)?;
        return Ok(());
    }
    native_move::move_new(source, target)
}

pub(crate) fn move_checked(
    source: &Path,
    target: &Path,
    expected: metadata::PathIdentity,
) -> io::Result<()> {
    if source == target {
        if metadata::path_identity(source)? != expected {
            return Err(io::Error::other("Файловый объект изменился"));
        }
        return Ok(());
    }
    native_move::move_checked(source, target, expected)
}

pub(crate) fn create_staging_dir(folder: &Path) -> io::Result<PathBuf> {
    for _ in 0..MAX_TEMP_ATTEMPTS {
        let path = temporary_sibling(folder);
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "cannot reserve a staging directory",
    ))
}

/// Транзакция владеет временным каталогом на целевом томе.
/// Имя файла сохраняет расширение для программ, которые выбирают формат по нему.
/// При отмене удаляется только временный файл и его пустой каталог.
#[derive(Debug)]
pub struct AtomicOutput {
    destination: PathBuf,
    staging: PathBuf,
    temporary: PathBuf,
}

impl AtomicOutput {
    /// Резервирует пустой файл для записи рядом с целевым путём.
    pub fn new(destination: &Path) -> io::Result<Self> {
        let destination = crate::paths::absolute_path(destination)?;
        let name = destination.file_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "output filename is missing")
        })?;
        let folder = destination.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "output parent is missing")
        })?;
        let staging = create_staging_dir(folder)?;
        let temporary = staging.join(name);
        if let Err(error) = File::create_new(&temporary) {
            let _ = fs::remove_dir(&staging);
            return Err(error);
        }
        Ok(Self {
            destination,
            staging,
            temporary,
        })
    }

    /// Возвращает путь промежуточного файла.
    pub fn path(&self) -> &Path {
        &self.temporary
    }

    /// До публикации нужно закрыть все дескрипторы записи.
    /// Любой существующий целевой файл, даже пустой, сохраняется.
    ///
    /// # Ошибки
    ///
    /// Возвращает `InvalidData` для промежуточного объекта неподходящего типа
    /// или пустого файла при `allow_empty == false`. Ошибка перемещения
    /// передаётся вызывающей стороне.
    pub fn publish(self, allow_empty: bool) -> io::Result<()> {
        let metadata = fs::symlink_metadata(&self.temporary)?;
        if !metadata.file_type().is_file() || (!allow_empty && metadata.len() == 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Операция не создала корректный выходной файл",
            ));
        }
        move_without_overwriting(&self.temporary, &self.destination)
    }
}

impl Drop for AtomicOutput {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.temporary);
        let _ = fs::remove_dir(&self.staging);
    }
}

/// Отдельный временный каталог на выбранном томе для промежуточных файлов CLI.
/// Все его содержимое удаляется по завершении работы.
#[derive(Debug)]
pub struct ScratchDir(PathBuf);

impl ScratchDir {
    /// Создаёт временный каталог, привязанный к текущему абсолютному пути родителя.
    pub fn new(parent: &Path) -> io::Result<Self> {
        // Абсолютный путь нужен и при удалении каталога в Drop.
        let parent = if parent.as_os_str().is_empty() {
            std::env::current_dir()?
        } else {
            std::path::absolute(parent)?
        };
        fs::create_dir_all(&parent)?;
        create_staging_dir(&parent).map(Self)
    }

    /// Возвращает путь каталога, действительный до уничтожения обёртки.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
