//! Интеграция с Windows: команды Проводника для текущего пользователя, ярлыки,
//! системные папки, открытие файлов и буфер обмена Проводника.
//! Каждое действие выполняется по запросу вызывающей стороны.
use std::{
    ffi::{c_void, OsStr, OsString},
    fs, io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};

mod com;
pub use com::{recycle_path, shortcut_path, write_shortcut, ShortcutLocation};

type Handle = *mut c_void;
type Hkey = *mut c_void;

const HKCU: Hkey = (-2147483647isize) as Hkey;
const REG_SZ: u32 = 1;
const KEY_SET_VALUE: u32 = 0x0002;
const KEY_QUERY_VALUE: u32 = 0x0001;
const RRF_RT_REG_SZ: u32 = 2;
const CF_HDROP: u32 = 15;
const GMEM_MOVEABLE: u32 = 2;

const CONTEXT_ROOTS: [&str; 2] = [
    r"Software\Classes\*\shell\AddToMultifora",
    r"Software\Classes\Directory\shell\AddToMultifora",
];
const OBSOLETE_ROOTS: [&str; 4] = [
    r"Software\Classes\*\shell\Multifora",
    r"Software\Classes\Directory\shell\Multifora",
    r"Software\Classes\Directory\Background\shell\Multifora",
    r"Software\Classes\Directory\Background\shell\AddToMultifora",
];

#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        root: Hkey,
        name: *const u16,
        reserved: u32,
        class: *mut u16,
        options: u32,
        access: u32,
        attributes: *const c_void,
        result: *mut Hkey,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: Hkey,
        name: *const u16,
        reserved: u32,
        kind: u32,
        value: *const u8,
        size: u32,
    ) -> i32;
    fn RegGetValueW(
        root: Hkey,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: Hkey) -> i32;
    fn RegDeleteTreeW(root: Hkey, name: *const u16) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        owner: Handle,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
    ) -> Handle;
    fn SHChangeNotify(event: i32, flags: u32, first: *const c_void, second: *const c_void);
    fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(memory: Handle) -> *mut c_void;
    fn GlobalUnlock(memory: Handle) -> i32;
    fn GlobalFree(memory: Handle) -> Handle;
}
#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: Handle) -> Handle;
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
fn wide(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut units: Vec<_> = value.encode_wide().collect();
    if units.contains(&0) {
        return Err(invalid("Строка содержит NUL"));
    }
    units.push(0);
    Ok(units)
}
fn wide_text(value: &str) -> io::Result<Vec<u16>> {
    wide(OsStr::new(value))
}
fn status(code: i32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code))
    }
}
pub(super) fn hresult(code: i32) -> io::Result<()> {
    if code >= 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("HRESULT 0x{:08X}", code as u32)))
    }
}

struct Key(Hkey);
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: обёртка владеет ключом, полученным от успешного RegCreateKeyExW.
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
fn set_value(root: &str, name: &str, value: &OsStr) -> io::Result<()> {
    let subkey = wide_text(root)?;
    let name = wide_text(name)?;
    let value = wide(value)?;
    let size = u32::try_from(
        value
            .len()
            .checked_mul(2)
            .ok_or_else(|| invalid("Registry string too long"))?,
    )
    .map_err(|_| invalid("Registry string too long"))?;
    let mut key = null_mut();
    // SAFETY: строки оканчиваются нулём, указатель результата ссылается на действительный HKEY.
    status(unsafe {
        RegCreateKeyExW(
            HKCU,
            subkey.as_ptr(),
            0,
            null_mut(),
            0,
            KEY_SET_VALUE | KEY_QUERY_VALUE,
            null(),
            &mut key,
            null_mut(),
        )
    })?;
    let key = Key(key);
    // SAFETY: буфер UTF-16 действителен для указанного числа байтов.
    status(unsafe { RegSetValueExW(key.0, name.as_ptr(), 0, REG_SZ, value.as_ptr().cast(), size) })
}
fn read_value(root: &str, name: &str) -> io::Result<Option<OsString>> {
    let root = wide_text(root)?;
    let name = wide_text(name)?;
    let mut size = 0u32;
    // SAFETY: запрашивается только размер, буфер данных не нужен.
    let code = unsafe {
        RegGetValueW(
            HKCU,
            root.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        )
    };
    if code == 2 || code == 3 {
        return Ok(None);
    }
    status(code)?;
    if size > 1024 * 1024 || !size.is_multiple_of(2) {
        return Err(invalid("Invalid registry string size"));
    }
    let mut buffer = vec![0u16; size as usize / 2 + 1];
    size = u32::try_from(buffer.len() * 2).map_err(|_| invalid("Registry string too long"))?;
    // SAFETY: выделено указанное число доступных для записи байтов.
    status(unsafe {
        RegGetValueW(
            HKCU,
            root.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    })?;
    let end = buffer.iter().position(|u| *u == 0).unwrap_or(buffer.len());
    Ok(Some(OsString::from_wide(&buffer[..end])))
}
fn remove_tree(root: &str) -> io::Result<()> {
    let name = wide_text(root)?;
    // SAFETY: HKCU — предопределённый ключ пользователя, имя оканчивается нулём.
    let code = unsafe { RegDeleteTreeW(HKCU, name.as_ptr()) };
    if code == 2 || code == 3 {
        Ok(())
    } else {
        status(code)
    }
}

fn quoted(path: &Path) -> io::Result<OsString> {
    let path = crate::paths::absolute_path(path)?;
    if path
        .as_os_str()
        .encode_wide()
        .any(|u| matches!(u, 0 | 34 | 10 | 13))
    {
        return Err(invalid("Некорректный путь приложения"));
    }
    let mut result = OsString::from("\"");
    result.push(path);
    result.push("\"");
    Ok(result)
}
pub fn context_menu_command(executable: &Path) -> io::Result<OsString> {
    let mut command = quoted(executable)?;
    command.push(" \"%1\"");
    Ok(command)
}
fn registration_matches(
    roots: &[&str],
    executable: &Path,
    verify_multiselect: bool,
) -> io::Result<bool> {
    let expected = context_menu_command(executable)?;
    for root in roots {
        if read_value(&format!("{root}\\command"), "")?.as_ref() != Some(&expected) {
            return Ok(false);
        }
        if verify_multiselect
            && !read_value(root, "MultiSelectModel")?
                .is_some_and(|model| model.eq_ignore_ascii_case("Player"))
        {
            return Ok(false);
        }
    }
    Ok(true)
}
fn register_at(roots: &[&str], executable: &Path, icon: Option<&Path>) -> io::Result<OsString> {
    let command = context_menu_command(executable)?;
    let icon_path = icon.unwrap_or(executable);
    let mut icon_value = quoted(icon_path)?;
    if icon_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("dll"))
    {
        icon_value.push(",0");
    }
    for root in roots {
        set_value(root, "MUIVerb", OsStr::new("Добавить в Мультифору"))?;
        set_value(root, "MultiSelectModel", OsStr::new("Player"))?;
        set_value(root, "Icon", &icon_value)?;
        set_value(&format!("{root}\\command"), "", &command)?;
    }
    Ok(command)
}
pub fn is_context_menu_registered(executable: &Path, verify_multiselect: bool) -> io::Result<bool> {
    registration_matches(&CONTEXT_ROOTS, executable, verify_multiselect)
}
pub fn register_context_menu(executable: &Path, icon: Option<&Path>) -> io::Result<OsString> {
    let command = register_at(&CONTEXT_ROOTS, executable, icon)?;
    for root in OBSOLETE_ROOTS {
        remove_tree(root)?;
    }
    refresh_shell();
    Ok(command)
}
pub fn unregister_context_menu() -> io::Result<()> {
    for root in CONTEXT_ROOTS.into_iter().chain(OBSOLETE_ROOTS) {
        remove_tree(root)?;
    }
    refresh_shell();
    Ok(())
}
pub fn refresh_shell() {
    // SAFETY: уведомление SHCNE_ASSOCCHANGED с SHCNF_IDLIST допускает пустые указатели на объекты.
    unsafe {
        SHChangeNotify(0x0800_0000, 0, null(), null());
    }
}
pub fn set_app_user_model_id() -> io::Result<()> {
    let id = wide_text("Multifora.App")?;
    // SAFETY: идентификатор приложения постоянен и оканчивается нулём.
    hresult(unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) })
}
pub fn open_path(path: &Path) -> io::Result<()> {
    let path = crate::paths::absolute_path(path)?;
    fs::metadata(&path)?;
    let path = wide(path.as_os_str())?;
    let verb = wide_text("open")?;
    // SAFETY: оболочка выполняет зарегистрированное действие без обратных вызовов и выходных указателей.
    let result =
        unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), path.as_ptr(), null(), null(), 1) }
            as isize;
    if result > 32 {
        Ok(())
    } else {
        Err(io::Error::other(format!("ShellExecuteW: {result}")))
    }
}

/// Запускает проверенный установщик через Windows UAC.
pub(crate) fn launch_installer_elevated(path: &Path) -> io::Result<()> {
    let path = crate::paths::absolute_path(path)?;
    let path = wide(path.as_os_str())?;
    let verb = wide_text("runas")?;
    let args = wide_text("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS")?;
    // SAFETY: строки оканчиваются нулём и действительны до завершения вызова.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            path.as_ptr(),
            args.as_ptr(),
            null(),
            1,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Не удалось запустить установщик: {result}"
        )))
    }
}

struct GlobalMemory(Handle);
impl Drop for GlobalMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: блок памяти принадлежит обёртке до передачи в буфер обмена.
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}
struct Clipboard;
impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: OpenClipboard успешно вызван в этом потоке.
        unsafe {
            CloseClipboard();
        }
    }
}

/// Записывает DROPFILES, затем пути UTF-16 с двойным нулём после последнего пути.
fn file_drop_bytes(paths: &[PathBuf]) -> io::Result<Vec<u8>> {
    if paths.is_empty() {
        return Err(invalid("Нет файлов для копирования"));
    }
    let mut result = vec![0u8; 20];
    result[..4].copy_from_slice(&20u32.to_le_bytes());
    result[16..20].copy_from_slice(&1u32.to_le_bytes()); // fWide включает UTF-16.
    for path in paths {
        let path = crate::paths::absolute_path(path)?;
        for unit in wide(path.as_os_str())? {
            result.extend_from_slice(&unit.to_le_bytes());
        }
    }
    result.extend_from_slice(&[0, 0]);
    Ok(result)
}

/// Копирует существующие файлы и папки как CF_HDROP для вставки из Проводника.
/// Параметр owner должен быть действительным HWND окна вызывающего потока.
pub fn copy_files_to_clipboard(owner: isize, paths: &[PathBuf]) -> io::Result<usize> {
    if owner == 0 {
        return Err(invalid("Clipboard requires a window handle"));
    }
    let existing: Vec<_> = paths.iter().filter(|path| path.exists()).cloned().collect();
    let data = file_drop_bytes(&existing)?;
    // SAFETY: перемещаемый блок содержит ровно data.len() байтов.
    let mut memory = GlobalMemory(unsafe { GlobalAlloc(GMEM_MOVEABLE, data.len()) });
    if memory.0.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: блок действителен, запись начинается после получения ненулевого указателя.
    let destination = unsafe { GlobalLock(memory.0) };
    if destination.is_null() {
        return Err(io::Error::last_os_error());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(data.as_ptr(), destination.cast(), data.len());
        GlobalUnlock(memory.0);
    }
    // SAFETY: вызывающая сторона передаёт окно-владелец. Обёртка закрывает буфер при любом выходе.
    if unsafe { OpenClipboard(owner as Handle) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _clipboard = Clipboard;
    if unsafe { EmptyClipboard() } == 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { SetClipboardData(CF_HDROP, memory.0) }.is_null() {
        return Err(io::Error::last_os_error());
    }
    memory.0 = null_mut(); // Память передана системе.
    Ok(existing.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::ScratchDir;

    // Проверяет запись и чтение настроек в выделенном тестовом разделе реестра.
    #[test]
    fn registry_roundtrip_in_isolated_test_key() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let executable = dir.path().join("Мультифора app.exe");
        fs::write(&executable, b"test").unwrap();
        let root = format!(
            "Software\\MultiforaMigrationTests\\{}-{}",
            std::process::id(),
            dir.path().file_name().unwrap().to_string_lossy()
        );
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = remove_tree(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        assert!(!registration_matches(&[&root], &executable, true).unwrap());
        let command = register_at(&[&root], &executable, None).unwrap();
        assert_eq!(command, context_menu_command(&executable).unwrap());
        assert!(registration_matches(&[&root], &executable, true).unwrap());
        assert_eq!(
            read_value(&root, "MUIVerb").unwrap().unwrap(),
            "Добавить в Мультифору"
        );
        remove_tree(&root).unwrap();
        assert!(!registration_matches(&[&root], &executable, true).unwrap());
    }

    // Проверяет кодировку UTF-16 и двойной нулевой терминатор данных для буфера обмена.
    #[test]
    fn clipboard_payload_uses_utf16_and_double_nul() {
        let path = PathBuf::from(r"C:\Фото\файл.txt");
        let bytes = file_drop_bytes(std::slice::from_ref(&path)).unwrap();
        assert_eq!(&bytes[..4], &20u32.to_le_bytes());
        assert_eq!(&bytes[16..20], &1u32.to_le_bytes());
        let (pairs, remainder) = bytes[20..].as_chunks::<2>();
        assert!(remainder.is_empty());
        let units: Vec<_> = pairs.iter().copied().map(u16::from_le_bytes).collect();
        assert_eq!(&units[units.len() - 2..], &[0, 0]);
        assert_eq!(
            OsString::from_wide(&units[..units.len() - 2]),
            path.as_os_str()
        );
    }
}
