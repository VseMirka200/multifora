//! Системные операции атомарного перемещения без перезаписи.
//! Проверка существования перед обычным переименованием допускает гонку.

use std::{io, path::Path};

#[cfg(windows)]
pub fn move_new(source: &Path, target: &Path) -> io::Result<()> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }

    let source = crate::paths::wide_api_path(source)?;
    let target = crate::paths::wide_api_path(target)?;
    // SAFETY: оба буфера путей UTF-16 действительны и оканчиваются нулём.
    // Нулевые флаги запрещают замену цели и копирование между томами.
    let result = unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub fn move_new(source: &Path, target: &Path) -> io::Result<()> {
    use std::{
        ffi::{c_char, c_int, c_uint, CString},
        os::unix::ffi::OsStrExt,
    };

    #[link(name = "c")]
    unsafe extern "C" {
        fn renameat2(
            old_dir: c_int,
            old_path: *const c_char,
            new_dir: c_int,
            new_path: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }

    const AT_FDCWD: c_int = -100;
    const RENAME_NOREPLACE: c_uint = 1;
    let encode = |path: &Path| {
        CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))
    };
    let source = encode(source)?;
    let target = encode(target)?;
    // SAFETY: строки C действительны и оканчиваются нулём. AT_FDCWD задаёт обычное
    // разрешение путей. RENAME_NOREPLACE атомарен на поддерживаемых файловых системах.
    let result = unsafe {
        renameat2(
            AT_FDCWD,
            source.as_ptr(),
            AT_FDCWD,
            target.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn move_new(_source: &Path, _target: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "atomic no-replace rename is supported on Windows and Linux",
    ))
}
