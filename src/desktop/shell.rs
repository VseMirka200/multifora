use super::native::wide;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR,
};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

const ROOTS: [&str; 2] = [
    r"Software\Classes\*\shell\AddToMultifora",
    r"Software\Classes\Directory\shell\AddToMultifora",
];
const OBSOLETE: [&str; 4] = [
    r"Software\Classes\*\shell\Multifora",
    r"Software\Classes\Directory\shell\Multifora",
    r"Software\Classes\Directory\Background\shell\Multifora",
    r"Software\Classes\Directory\Background\shell\AddToMultifora",
];

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn result(code: WIN32_ERROR) -> io::Result<()> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

fn key(path: &str) -> io::Result<Key> {
    let mut handle = null_mut();
    result(unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut handle,
            null_mut(),
        )
    })?;
    Ok(Key(handle))
}

fn value(key: &Key, name: &str, data: &[u16]) -> io::Result<()> {
    result(unsafe {
        RegSetValueExW(
            key.0,
            wide(name).as_ptr(),
            0,
            REG_SZ,
            data.as_ptr().cast(),
            size_of_val(data) as u32,
        )
    })
}

fn remove(path: &str) -> io::Result<()> {
    let code = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(path).as_ptr()) };
    if matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(());
    }
    result(code)
}

pub(super) fn context_menu(register: bool) -> io::Result<()> {
    if register {
        let exe = std::env::current_exe()?;
        let icon_file = wide(super::native::icon_path().unwrap_or_else(|| exe.clone()));
        let exe = wide(exe);
        let command = ['"' as u16]
            .into_iter()
            .chain(exe.iter().copied().take(exe.len() - 1))
            .chain(wide("\" \"%1\""))
            .collect::<Vec<_>>();
        let icon = ['"' as u16]
            .into_iter()
            .chain(icon_file.iter().copied().take(icon_file.len() - 1))
            .chain(wide("\",0"))
            .collect::<Vec<_>>();
        for root in ROOTS {
            let entry = key(root)?;
            value(&entry, "MUIVerb", &wide("Добавить в Мультифору"))?;
            value(&entry, "MultiSelectModel", &wide("Player"))?;
            value(&entry, "Icon", &icon)?;
            value(&key(&format!("{root}\\command"))?, "", &command)?;
        }
    } else {
        for root in ROOTS {
            remove(root)?;
        }
    }
    for root in OBSOLETE {
        remove(root)?;
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
    Ok(())
}

pub(super) fn shortcut(desktop: bool) -> io::Result<()> {
    // Пути передаются через окружение дочернего процесса и остаются данными.
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$shell = New-Object -ComObject WScript.Shell
$folder = $shell.SpecialFolders.Item($env:MULTIFORA_SHORTCUT_FOLDER)
$path = Join-Path -Path $folder -ChildPath 'Мультифора.lnk'
$link = $shell.CreateShortcut($path)
$link.TargetPath = $env:MULTIFORA_SHORTCUT_EXE
$link.WorkingDirectory = Split-Path -LiteralPath $env:MULTIFORA_SHORTCUT_EXE
$link.IconLocation = "$env:MULTIFORA_SHORTCUT_ICON,0"
$link.Description = 'Мультифора'
$link.Save()
"#;
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::other("Не найдена папка Windows"))?;
    let powershell = PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let executable = std::env::current_exe()?;
    let icon = super::native::icon_path().unwrap_or_else(|| executable.clone());
    let result = Command::new(powershell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            SCRIPT,
        ])
        .env(
            "MULTIFORA_SHORTCUT_FOLDER",
            if desktop { "Desktop" } else { "Programs" },
        )
        .env("MULTIFORA_SHORTCUT_EXE", executable)
        .env("MULTIFORA_SHORTCUT_ICON", icon)
        .creation_flags(0x0800_0000)
        .output()?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "Не удалось создать ярлык ({})",
            result.status
        )));
    }
    Ok(())
}
