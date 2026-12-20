//! Системные операции атомарного перемещения без перезаписи.
//! Проверка существования перед обычным переименованием допускает гонку.

use std::{io, path::Path};

use super::metadata::PathIdentity;

#[cfg(windows)]
pub(super) fn move_checked(source: &Path, target: &Path, expected: PathIdentity) -> io::Result<()> {
    use std::{
        mem::{offset_of, size_of},
        os::windows::io::AsRawHandle,
        ptr,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FileRenameInfo, SetFileInformationByHandle, FILE_RENAME_INFO,
    };

    let file = open_checked(source, expected)?;
    let name = crate::paths::wide_api_path(target)?;
    let offset = offset_of!(FILE_RENAME_INFO, FileName);
    let name_length = (name.len() - 1) * size_of::<u16>();
    let size = (offset + name_length + size_of::<u16>()).max(size_of::<FILE_RENAME_INFO>());
    let size = u32::try_from(size).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut buffer = vec![0_usize; (size as usize).div_ceil(size_of::<usize>())];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: буфер выровнен и вмещает заголовок и имя. Нулевые флаги запрещают замену цели.
    // Проверка идентификатора и перемещение используют один открытый дескриптор исходника.
    let result = unsafe {
        (*info).FileNameLength = name_length as u32;
        ptr::copy_nonoverlapping(
            name.as_ptr(),
            buffer.as_mut_ptr().cast::<u8>().add(offset).cast(),
            name.len(),
        );
        SetFileInformationByHandle(file.as_raw_handle(), FileRenameInfo, info.cast(), size)
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn open_checked(source: &Path, expected: PathIdentity) -> io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE,
    };

    let file = std::fs::OpenOptions::new()
        .access_mode(DELETE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(source)?;
    if super::metadata::identity_for_handle(&file)? != expected {
        return Err(changed_source(source));
    }
    Ok(file)
}

#[cfg(windows)]
pub(crate) fn remove_checked(path: &Path, expected: PathIdentity) -> io::Result<()> {
    use std::{mem::size_of, os::windows::io::AsRawHandle, ptr};
    use windows_sys::Win32::Storage::FileSystem::{
        FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO,
    };

    let file = open_checked(path, expected)?;
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: буфер содержит признак удаления. Дескриптор относится к уже проверенному объекту.
    let result = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            ptr::from_ref(&info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub(crate) fn remove_checked(path: &Path, expected: PathIdentity) -> io::Result<()> {
    if super::metadata::path_identity(path)? != expected {
        return Err(changed_source(path));
    }
    std::fs::remove_file(path)
}

#[cfg(not(windows))]
pub(super) fn move_checked(source: &Path, target: &Path, expected: PathIdentity) -> io::Result<()> {
    if super::metadata::path_identity(source)? != expected {
        return Err(changed_source(source));
    }
    move_new(source, target)
}

fn changed_source(source: &Path) -> io::Error {
    io::Error::other(format!("Файловый объект изменился: {}", source.display()))
}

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
