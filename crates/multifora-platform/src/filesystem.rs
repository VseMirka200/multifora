//! Safe publication of completed files. Staging is on the destination volume.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::native_move;

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
pub(crate) const MAX_TEMP_ATTEMPTS: usize = 1024;

pub(crate) fn temporary_sibling(folder: &Path) -> PathBuf {
    let counter = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    folder.join(format!(
        ".__multifora_{:08x}_{counter:016x}.tmp",
        std::process::id()
    ))
}

pub fn lexists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Move within the same volume without replacing any destination object.
pub fn move_without_overwriting(source: &Path, target: &Path) -> io::Result<()> {
    if source == target {
        fs::symlink_metadata(source)?;
        return Ok(());
    }
    native_move::move_new(source, target)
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

/// An exclusive, same-volume staging directory. Its output filename keeps the
/// original extension for tools that select the format by suffix. Dropping an
/// unpublished transaction removes only its staged file and its empty directory.
#[derive(Debug)]
pub struct AtomicOutput {
    destination: PathBuf,
    staging: PathBuf,
    temporary: PathBuf,
}

impl AtomicOutput {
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

    pub fn path(&self) -> &Path {
        &self.temporary
    }

    /// The caller must close all writer handles before publishing. No existing
    /// output, including an empty file, is ever replaced.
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


/// Private scratch directory on a chosen volume. Used for CLI-produced
/// intermediate files; ownership is exclusive and all contents are temporary.
#[derive(Debug)]
pub struct ScratchDir(PathBuf);

impl ScratchDir {
    pub fn new(parent: &Path) -> io::Result<Self> {
        fs::create_dir_all(parent)?;
        create_staging_dir(parent).map(Self)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
