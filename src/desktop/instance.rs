use super::native::wide;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::ptr::null;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM,
};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SMTO_ABORTIFHUNG, SMTO_BLOCK, SW_RESTORE, SendMessageTimeoutW,
    SetForegroundWindow, ShowWindow, WM_COPYDATA,
};

const MESSAGE: usize = 0x4d465201;
const MAX_UNITS: usize = 256 * 1024;
const WINDOW_CLASS: &str = "MultiforaRustDesktop";

pub(super) struct Instance(HANDLE);

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub(super) fn class() -> Vec<u16> {
    wide(WINDOW_CLASS)
}

pub(super) fn guard(paths: &[PathBuf]) -> io::Result<Option<Instance>> {
    let name = wide("Local\\MultiforaRustDesktop");
    let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    let error = unsafe { GetLastError() };
    if handle.is_null() {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    let instance = Instance(handle);
    if error != ERROR_ALREADY_EXISTS {
        return Ok(Some(instance));
    }
    forward(paths)?;
    Ok(None)
}

fn forward(paths: &[PathBuf]) -> io::Result<()> {
    let mut payload = Vec::new();
    for path in paths {
        let absolute = std::path::absolute(path)?;
        payload.extend(absolute.as_os_str().encode_wide());
        payload.push(0);
    }
    if payload.len() > MAX_UNITS {
        return Err(io::Error::other(
            "Слишком большой список файлов для передачи в открытое окно",
        ));
    }
    let data = COPYDATASTRUCT {
        dwData: MESSAGE,
        cbData: size_of_val(payload.as_slice()) as u32,
        lpData: payload.as_mut_ptr().cast(),
    };
    let class = class();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        let window = unsafe { FindWindowW(class.as_ptr(), null()) };
        if !window.is_null() {
            let mut accepted = 0;
            let sent = unsafe {
                SendMessageTimeoutW(
                    window,
                    WM_COPYDATA,
                    0,
                    &data as *const _ as LPARAM,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    250,
                    &mut accepted,
                )
            };
            if sent != 0 && accepted == 1 {
                unsafe {
                    if IsIconic(window) != 0 {
                        ShowWindow(window, SW_RESTORE);
                    }
                    SetForegroundWindow(window);
                }
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(io::Error::other(
        "Открытое окно Мультифоры не приняло файлы",
    ))
}

/// Вызывается в оконной процедуре, пока Windows удерживает буфер WM_COPYDATA.
pub(super) unsafe fn decode(lparam: LPARAM) -> Option<Vec<PathBuf>> {
    let data = unsafe { (lparam as *const COPYDATASTRUCT).as_ref()? };
    let bytes = data.cbData as usize;
    if data.dwData != MESSAGE
        || bytes > MAX_UNITS * size_of::<u16>()
        || !bytes.is_multiple_of(size_of::<u16>())
    {
        return None;
    }
    if bytes == 0 {
        return Some(Vec::new());
    }
    if data.lpData.is_null() {
        return None;
    }
    // Буфер WM_COPYDATA допускает произвольное выравнивание.
    let payload = unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), bytes) };
    let units: Vec<_> = payload
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    if units.last() != Some(&0) {
        return None;
    }
    Some(
        units
            .split(|&unit| unit == 0)
            .filter(|path| !path.is_empty())
            .map(|path| PathBuf::from(std::ffi::OsString::from_wide(path)))
            .filter(|path| path.is_absolute())
            .collect(),
    )
}
