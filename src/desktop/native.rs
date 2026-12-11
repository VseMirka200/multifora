use std::ffi::{OsStr, OsString};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub(super) fn create(
    owner: HWND,
    id: u16,
    class: &str,
    text: &str,
    styles: u32,
) -> io::Result<HWND> {
    let window = unsafe {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | styles,
            0,
            0,
            0,
            0,
            owner,
            id as usize as HMENU,
            null_mut(),
            null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    unsafe {
        SendMessageW(
            window,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as WPARAM,
            1,
        )
    };
    Ok(window)
}

pub(super) fn send(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe { SendMessageW(window, message, wparam, lparam) }
}

pub(super) fn set_text(window: HWND, value: &str) {
    unsafe { SetWindowTextW(window, wide(value).as_ptr()) };
}

pub(super) fn text(window: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(window) };
    let mut value = vec![0u16; length.max(0) as usize + 1];
    let copied = unsafe { GetWindowTextW(window, value.as_mut_ptr(), value.len() as i32) };
    String::from_utf16_lossy(&value[..copied.max(0) as usize])
}

pub(super) fn message(owner: HWND, body: &str, flags: u32) -> i32 {
    unsafe {
        MessageBoxW(
            owner,
            wide(body).as_ptr(),
            wide("Мультифора").as_ptr(),
            flags,
        )
    }
}

pub(super) fn open(owner: HWND, target: &Path) -> io::Result<()> {
    let result = unsafe {
        ShellExecuteW(
            owner,
            wide("open").as_ptr(),
            wide(target).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err(io::Error::other(format!(
            "Не удалось открыть «{}»",
            target.display()
        )));
    }
    Ok(())
}

pub(super) fn dialog(owner: HWND, save_extension: Option<&str>) -> io::Result<Vec<PathBuf>> {
    let filter = match save_extension {
        Some("docx") => "Документ Word (*.docx)\0*.docx\0",
        Some(_) => "Документ PDF (*.pdf)\0*.pdf\0",
        None => "Все файлы (*.*)\0*.*\0",
    };
    choose_file(owner, filter, save_extension, save_extension.is_none())
}

pub(super) fn template_dialog(owner: HWND, save: bool) -> io::Result<Option<PathBuf>> {
    Ok(choose_file(
        owner,
        "Шаблоны JSON (*.json)\0*.json\0",
        save.then_some("json"),
        false,
    )?
    .into_iter()
    .next())
}

fn choose_file(
    owner: HWND,
    filter: &str,
    save_extension: Option<&str>,
    multiple: bool,
) -> io::Result<Vec<PathBuf>> {
    let mut file = vec![0u16; 65_536];
    let filter = wide(filter);
    let confirm_overwrite = save_extension == Some("json");
    let extension = save_extension.map(wide);
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        nFilterIndex: 1,
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..unsafe { zeroed() }
    };
    let accepted = if let Some(extension) = &extension {
        options.lpstrDefExt = extension.as_ptr();
        if confirm_overwrite {
            options.Flags |= OFN_OVERWRITEPROMPT;
        }
        unsafe { GetSaveFileNameW(&mut options) }
    } else {
        options.Flags |= OFN_FILEMUSTEXIST;
        if multiple {
            options.Flags |= OFN_ALLOWMULTISELECT;
        }
        unsafe { GetOpenFileNameW(&mut options) }
    };
    if accepted == 0 {
        let code = unsafe { CommDlgExtendedError() };
        return if code == 0 {
            Ok(Vec::new())
        } else {
            Err(io::Error::other(format!("Ошибка выбора файла ({code})")))
        };
    }
    let mut parts = file
        .split(|&ch| ch == 0)
        .take_while(|part| !part.is_empty());
    let Some(first) = parts.next() else {
        return Ok(Vec::new());
    };
    let folder = PathBuf::from(OsString::from_wide(first));
    let paths: Vec<_> = parts
        .map(|part| folder.join(OsString::from_wide(part)))
        .collect();
    Ok(if paths.is_empty() {
        vec![folder]
    } else {
        paths
    })
}

pub(super) fn drop_paths(handle: HDROP) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let count = unsafe { DragQueryFileW(handle, u32::MAX, null_mut(), 0) };
    for index in 0..count {
        let length = unsafe { DragQueryFileW(handle, index, null_mut(), 0) };
        let mut name = vec![0; length as usize + 1];
        let written = unsafe { DragQueryFileW(handle, index, name.as_mut_ptr(), length + 1) };
        if written > 0 {
            paths.push(PathBuf::from(OsString::from_wide(
                &name[..written as usize],
            )));
        }
    }
    unsafe { DragFinish(handle) };
    paths
}
