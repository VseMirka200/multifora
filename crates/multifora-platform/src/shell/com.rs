//! Адаптер COM для ярлыков и системных папок Windows.
use super::{hresult, invalid, wide, Handle};
use std::{
    ffi::{c_void, OsString},
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null_mut, NonNull},
};

#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}
const CLSID_SHELL_LINK: Guid = Guid {
    d1: 0x00021401,
    d2: 0,
    d3: 0,
    d4: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_SHELL_LINK_W: Guid = Guid {
    d1: 0x000214f9,
    d2: 0,
    d3: 0,
    d4: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_PERSIST_FILE: Guid = Guid {
    d1: 0x0000010b,
    d2: 0,
    d3: 0,
    d4: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const DESKTOP: Guid = Guid {
    d1: 0xb4bfcc3a,
    d2: 0xdb2c,
    d3: 0x424c,
    d4: [0xb0, 0x29, 0x7f, 0xe9, 0x9a, 0x87, 0xc6, 0x41],
};
const PROGRAMS: Guid = Guid {
    d1: 0xa77f5d77,
    d2: 0x2e2b,
    d3: 0x44c3,
    d4: [0xa6, 0xa2, 0xab, 0xa6, 0x01, 0x05, 0x4a, 0x51],
};

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, mode: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: Handle,
        context: u32,
        iid: *const Guid,
        output: *mut Handle,
    ) -> i32;
    fn CoTaskMemFree(memory: Handle);
}
#[link(name = "shell32")]
extern "system" {
    fn SHGetKnownFolderPath(
        folder: *const Guid,
        flags: u32,
        token: Handle,
        output: *mut *mut u16,
    ) -> i32;
}

struct Apartment;
impl Apartment {
    fn enter() -> io::Result<Self> {
        // SAFETY: Drop уравновешивает инициализацию, включая S_FALSE. Интерфейс вызывает её из потока STA.
        hresult(unsafe { CoInitializeEx(null_mut(), 2) })?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
type Query = unsafe extern "system" fn(Handle, *const Guid, *mut Handle) -> i32;
type Release = unsafe extern "system" fn(Handle) -> u32;
type TextSetter = unsafe extern "system" fn(Handle, *const u16) -> i32;
type IconSetter = unsafe extern "system" fn(Handle, *const u16, i32) -> i32;
type Save = unsafe extern "system" fn(Handle, *const u16, i32) -> i32;

#[repr(C)]
struct UnknownTable {
    query: Query,
    add_ref: usize,
    release: Release,
}
#[repr(C)]
struct ShellLinkTable {
    unknown: UnknownTable,
    get_path: usize,
    get_id_list: usize,
    set_id_list: usize,
    get_description: usize,
    set_description: TextSetter,
    get_working_directory: usize,
    set_working_directory: TextSetter,
    get_arguments: usize,
    set_arguments: TextSetter,
    get_hotkey: usize,
    set_hotkey: usize,
    get_show_cmd: usize,
    set_show_cmd: usize,
    get_icon_location: usize,
    set_icon_location: IconSetter,
    set_relative_path: usize,
    resolve: usize,
    set_path: TextSetter,
}
#[repr(C)]
struct PersistFileTable {
    unknown: UnknownTable,
    get_class_id: usize,
    is_dirty: usize,
    load: usize,
    save: Save,
}
struct ComObject(NonNull<c_void>);
impl ComObject {
    fn from_raw(value: Handle) -> io::Result<Self> {
        NonNull::new(value)
            .map(Self)
            .ok_or_else(|| io::Error::other("COM returned a null interface"))
    }
    fn raw(&self) -> Handle {
        self.0.as_ptr()
    }
    // SAFETY: вызывающая сторона выбирает структуру интерфейса по его IID.
    unsafe fn table<T>(&self) -> &T {
        unsafe { &**self.raw().cast::<*const T>() }
    }
    fn query(&self, iid: &Guid) -> io::Result<Self> {
        let mut output = null_mut();
        // SAFETY: интерфейсы COM начинаются с IUnknown, успешный вызов передаёт владение ссылкой.
        let table = unsafe { self.table::<UnknownTable>() };
        hresult(unsafe { (table.query)(self.raw(), iid, &mut output) })?;
        Self::from_raw(output)
    }
}
impl Drop for ComObject {
    fn drop(&mut self) {
        // SAFETY: каждая обёртка владеет одной ссылкой COM.
        unsafe {
            (self.table::<UnknownTable>().release)(self.raw());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutLocation {
    Desktop,
    StartMenu,
}
pub fn shortcut_path(location: ShortcutLocation) -> io::Result<PathBuf> {
    let _apartment = Apartment::enter()?;
    let folder = match location {
        ShortcutLocation::Desktop => &DESKTOP,
        ShortcutLocation::StartMenu => &PROGRAMS,
    };
    let mut output = null_mut();
    // SAFETY: GUID папки статичен, система выделяет строку с завершающим нулём.
    hresult(unsafe { SHGetKnownFolderPath(folder, 0, null_mut(), &mut output) })?;
    if output.is_null() {
        return Err(io::Error::other("Known folder returned no path"));
    }
    struct Allocation(*mut u16);
    impl Drop for Allocation {
        fn drop(&mut self) {
            unsafe {
                CoTaskMemFree(self.0.cast());
            }
        }
    }
    let output = Allocation(output);
    // SAFETY: SHGetKnownFolderPath возвращает буфер UTF-16 с завершающим нулём.
    let mut len = 0;
    while unsafe { *output.0.add(len) } != 0 {
        len += 1;
    }
    let folder = OsString::from_wide(unsafe { std::slice::from_raw_parts(output.0, len) });
    Ok(PathBuf::from(folder).join("Мультифора.lnk"))
}

/// Создаёт файл .lnk через IShellLinkW и IPersistFile. Сначала сохраняет его
/// в отдельном каталоге, чтобы ошибка COM не повредила существующий ярлык.
pub fn write_shortcut(
    destination: &Path,
    executable: &Path,
    icon: Option<&Path>,
) -> io::Result<()> {
    let destination = crate::paths::absolute_path(destination)?;
    if !destination
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
    {
        return Err(invalid("Ярлык должен иметь расширение .lnk"));
    }
    let executable = crate::paths::absolute_path(executable)?;
    if !fs::metadata(&executable)?.is_file() {
        return Err(invalid("Исполняемый файл недоступен"));
    }
    let directory = executable
        .parent()
        .ok_or_else(|| invalid("Нет рабочей папки"))?;
    let target = wide(executable.as_os_str())?;
    let working = wide(directory.as_os_str())?;
    let icon = crate::paths::absolute_path(icon.unwrap_or(&executable))?;
    let icon = wide(icon.as_os_str())?;
    let empty = [0u16];
    let description = super::wide_text("Мультифора")?;
    let _apartment = Apartment::enter()?;
    let mut raw = null_mut();
    // SAFETY: CLSID_ShellLink и IID_IShellLinkW выбирают интерфейс внутрипроцессного сервера COM.
    hresult(unsafe {
        CoCreateInstance(
            &CLSID_SHELL_LINK,
            null_mut(),
            1,
            &IID_SHELL_LINK_W,
            &mut raw,
        )
    })?;
    let link = ComObject::from_raw(raw)?;
    // SAFETY: IID соответствует IShellLinkW, таблица методов соответствует его ABI.
    let table = unsafe { link.table::<ShellLinkTable>() };
    unsafe {
        hresult((table.set_path)(link.raw(), target.as_ptr()))?;
        hresult((table.set_working_directory)(link.raw(), working.as_ptr()))?;
        hresult((table.set_arguments)(link.raw(), empty.as_ptr()))?;
        hresult((table.set_description)(link.raw(), description.as_ptr()))?;
        hresult((table.set_icon_location)(link.raw(), icon.as_ptr(), 0))?;
    }
    let persist = link.query(&IID_PERSIST_FILE)?;
    let parent = destination
        .parent()
        .ok_or_else(|| invalid("Нет папки ярлыка"))?;
    let scratch = crate::filesystem::ScratchDir::new(parent)?;
    let staged = scratch.path().join("multifora.lnk");
    let staged_wide = wide(staged.as_os_str())?;
    // SAFETY: QueryInterface вернул IPersistFile, имя временного файла оканчивается нулём.
    hresult(unsafe {
        (persist.table::<PersistFileTable>().save)(persist.raw(), staged_wide.as_ptr(), 1)
    })?;
    drop(persist);
    drop(link);
    if fs::metadata(&staged)?.len() == 0 {
        return Err(io::Error::other("Пустой ярлык"));
    }
    fs::rename(staged, destination)
}

// Для перемещения в корзину используется IFileOperation.
// Флаг RECYCLEONDELETE явно запрашивает помещение в корзину.
const CLSID_FILE_OPERATION: Guid = Guid {
    d1: 0x3ad05575,
    d2: 0x8857,
    d3: 0x4850,
    d4: [0x92, 0x77, 0x11, 0xb8, 0x5b, 0xdb, 0x8e, 0x09],
};
const IID_FILE_OPERATION: Guid = Guid {
    d1: 0x947aab5f,
    d2: 0x0a5c,
    d3: 0x4c13,
    d4: [0xb4, 0xd6, 0x4b, 0xf7, 0x83, 0x6f, 0xc9, 0xf8],
};
const IID_SHELL_ITEM: Guid = Guid {
    d1: 0x43826d1e,
    d2: 0xe718,
    d3: 0x42ee,
    d4: [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
};
const FOF_ALLOWUNDO: u32 = 0x0040;
const FOF_WANTNUKEWARNING: u32 = 0x4000;
const FOFX_RECYCLEONDELETE: u32 = 0x0008_0000;
const FOFX_EARLYFAILURE: u32 = 0x0010_0000;
const RECYCLE_FLAGS: u32 =
    FOF_ALLOWUNDO | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE;

#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(
        path: *const u16,
        bind: Handle,
        iid: *const Guid,
        result: *mut Handle,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetVolumePathNameW(path: *const u16, volume: *mut u16, count: u32) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
}

#[repr(C)]
struct FileOperationTable {
    unknown: UnknownTable,
    advise: usize,
    unadvise: usize,
    set_operation_flags: unsafe extern "system" fn(Handle, u32) -> i32,
    set_progress_message: usize,
    set_progress_dialog: usize,
    set_properties: usize,
    set_owner_window: unsafe extern "system" fn(Handle, Handle) -> i32,
    apply_properties_to_item: usize,
    apply_properties_to_items: usize,
    rename_item: usize,
    rename_items: usize,
    move_item: usize,
    move_items: usize,
    copy_item: usize,
    copy_items: usize,
    delete_item: unsafe extern "system" fn(Handle, Handle, Handle) -> i32,
    delete_items: usize,
    new_item: usize,
    perform_operations: unsafe extern "system" fn(Handle) -> i32,
    get_any_operations_aborted: unsafe extern "system" fn(Handle, *mut i32) -> i32,
}

fn recyclable_path(path: &Path) -> io::Result<PathBuf> {
    use std::os::windows::fs::MetadataExt;

    let path = crate::paths::absolute_path(path)?;
    if path.parent().is_none() {
        return Err(invalid("Нельзя перемещать корень диска в корзину"));
    }
    let metadata = fs::symlink_metadata(&path)?;
    // Отклоняем точки повторной обработки, чтобы операция не затронула другой путь.
    if metadata.file_attributes() & 0x400 != 0 {
        return Err(invalid(
            "Корзина для точек повторной обработки не поддерживается",
        ));
    }
    let name = wide(path.as_os_str())?;
    let mut volume = vec![0u16; 32768];
    // SAFETY: имя оканчивается нулём, буфер тома доступен для записи указанного размера.
    if unsafe { GetVolumePathNameW(name.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // Корзина может отсутствовать на съёмных и сетевых носителях.
    // Поэтому операция допускается только на локальных несъёмных томах.
    if unsafe { GetDriveTypeW(volume.as_ptr()) } != 3 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Для этого диска безопасное перемещение в корзину недоступно",
        ));
    }
    Ok(path)
}

/// Перемещает один объект в корзину. Отмена или ошибка возвращается вызывающему коду.
/// Повтор операции с окончательным удалением запрещён.
pub fn recycle_path(owner: isize, path: &Path) -> io::Result<()> {
    let path = recyclable_path(path)?;
    let name = wide(path.as_os_str())?;
    let _apartment = Apartment::enter()?;
    let mut raw = null_mut();
    // SAFETY: CLSID и IID выбирают документированный интерфейс IFileOperation.
    hresult(unsafe {
        CoCreateInstance(
            &CLSID_FILE_OPERATION,
            null_mut(),
            1,
            &IID_FILE_OPERATION,
            &mut raw,
        )
    })?;
    let operation = ComObject::from_raw(raw)?;
    let mut raw_item = null_mut();
    // SAFETY: абсолютный путь оканчивается нулём, контекст привязки нулевой, выходной указатель действителен.
    hresult(unsafe {
        SHCreateItemFromParsingName(name.as_ptr(), null_mut(), &IID_SHELL_ITEM, &mut raw_item)
    })?;
    let item = ComObject::from_raw(raw_item)?;
    // SAFETY: обе ссылки на интерфейсы действительны до завершения PerformOperations.
    let table = unsafe { operation.table::<FileOperationTable>() };
    let mut aborted = 0;
    unsafe {
        hresult((table.set_operation_flags)(operation.raw(), RECYCLE_FLAGS))?;
        if owner != 0 {
            hresult((table.set_owner_window)(operation.raw(), owner as Handle))?;
        }
        hresult((table.delete_item)(operation.raw(), item.raw(), null_mut()))?;
        hresult((table.perform_operations)(operation.raw()))?;
        hresult((table.get_any_operations_aborted)(
            operation.raw(),
            &mut aborted,
        ))?;
    }
    if aborted != 0 {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Перемещение в корзину отменено",
        ));
    }
    if crate::filesystem::lexists(&path)? {
        return Err(io::Error::other("Файл не перемещён в корзину"));
    }
    Ok(())
}

#[cfg(test)]
mod recycle_tests {
    use super::*;

    // Проверяет отклонение отсутствующего пути и корня диска.
    #[test]
    fn rejects_missing_paths_and_root() {
        let scratch = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        assert!(recyclable_path(&scratch.path().join("missing.txt")).is_err());
        let root = scratch.path().ancestors().last().unwrap();
        assert!(recyclable_path(root).is_err());
        assert_ne!(RECYCLE_FLAGS & FOFX_RECYCLEONDELETE, 0);
    }

    // Тесту нужен интерактивный сеанс Windows с включённой корзиной.
    // В служебном сеансе CI корзина может быть недоступна.
    // Проверяет перемещение реального файла и каталога в корзину Windows.
    #[test]
    #[ignore = "требуется интерактивный сеанс Windows с корзиной"]
    fn recycles_real_file_and_directory() {
        let scratch = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let file = scratch.path().join("multifora-recycle-file.txt");
        let folder = scratch.path().join("multifora-recycle-folder");
        fs::write(&file, b"recycle test").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("content.txt"), b"folder test").unwrap();
        recycle_path(0, &file).unwrap();
        recycle_path(0, &folder).unwrap();
        assert!(!file.exists());
        assert!(!folder.exists());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет создание настоящего ярлыка Windows без запуска PowerShell.
    #[test]
    fn creates_a_real_shell_link_without_powershell() {
        let folder = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let executable = std::env::current_exe().unwrap();
        let link = folder.path().join("Мультифора.lnk");
        write_shortcut(&link, &executable, None).unwrap();
        let bytes = fs::read(&link).unwrap();
        assert_eq!(&bytes[..4], &0x4cu32.to_le_bytes()); // Размер заголовка Shell Link.
        assert_eq!(&bytes[4..8], &0x00021401u32.to_le_bytes());
        write_shortcut(&link, &executable, None).unwrap();
        assert!(!fs::read(&link).unwrap().is_empty());
    }
}
