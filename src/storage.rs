use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) struct Scratch {
    path: PathBuf,
    remove_on_drop: bool,
}

impl Scratch {
    pub(crate) fn new(parent: &Path) -> io::Result<Self> {
        let directory = parent.join(format!(".__multifora_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&directory)?;
        Ok(Self {
            path: directory,
            remove_on_drop: true,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn keep(mut self) {
        self.remove_on_drop = false;
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if self.remove_on_drop {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub(crate) fn path_key(path: &Path) -> io::Result<String> {
    let path = std::path::absolute(path)?;
    let directory = path.parent().zip(path.file_name());
    if let Some((parent, name)) = directory {
        match fs::canonicalize(parent) {
            Ok(parent) => return Ok(parent.join(name).to_string_lossy().to_lowercase()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(path.to_string_lossy().to_lowercase())
}

pub(crate) fn occupied(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn numbered(path: &Path, number: usize) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_os_string();
    name.push(format!("_{number}"));
    if let Some(ext) = path.extension() {
        name.push(".");
        name.push(ext);
    }
    path.with_file_name(name)
}

#[cfg(windows)]
pub(crate) fn move_new(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    let wide = |path: &Path| -> io::Result<Vec<u16>> {
        let mut path: Vec<u16> = path.as_os_str().encode_wide().collect();
        if path.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Нулевой символ в пути",
            ));
        }
        path.push(0);
        Ok(path)
    };
    let source = wide(source)?;
    let destination = wide(destination)?;
    // Без MOVEFILE_REPLACE_EXISTING проверку коллизии выполняет сама файловая система.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn move_new(source: &Path, destination: &Path) -> io::Result<()> {
    fs::hard_link(source, destination)?;
    if let Err(error) = fs::remove_file(source) {
        let _ = fs::remove_file(destination);
        return Err(error);
    }
    Ok(())
}

pub(crate) fn checkpoint(cancelled: &impl Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Операция отменена",
        ));
    }
    Ok(())
}
