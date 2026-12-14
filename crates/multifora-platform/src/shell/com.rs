//! Narrow COM adapter for the Windows shell link and known-folder interfaces.
//! No PowerShell or Python is involved in creating a .lnk file.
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
        // SAFETY: balanced by Drop, including S_FALSE. GUI should call on an STA thread.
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
    // SAFETY: caller selects the interface layout corresponding to its IID.
    unsafe fn table<T>(&self) -> &T {
        unsafe { &**self.raw().cast::<*const T>() }
    }
    fn query(&self, iid: &Guid) -> io::Result<Self> {
        let mut output = null_mut();
        // SAFETY: all COM interfaces start with IUnknown; output is owned on success.
        let table = unsafe { self.table::<UnknownTable>() };
        hresult(unsafe { (table.query)(self.raw(), iid, &mut output) })?;
        Self::from_raw(output)
    }
}
impl Drop for ComObject {
    fn drop(&mut self) {
        // SAFETY: each wrapper owns one COM reference.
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
    // SAFETY: known-folder GUID is static, system allocates a terminated string.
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
    // SAFETY: SHGetKnownFolderPath promises a NUL-terminated UTF-16 buffer.
    let mut len = 0;
    while unsafe { *output.0.add(len) } != 0 {
        len += 1;
    }
    let folder = OsString::from_wide(unsafe { std::slice::from_raw_parts(output.0, len) });
    Ok(PathBuf::from(folder).join("Мультифора.lnk"))
}

/// Write the real .lnk via IShellLinkW and IPersistFile. Save to a private
/// directory first so a failed COM operation cannot damage an existing link.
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
    // SAFETY: CLSID_ShellLink, IID_IShellLinkW, in-proc COM server.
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
    // SAFETY: interface IID is IShellLinkW and the vtable matches its documented ABI.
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
    // SAFETY: QueryInterface returned IPersistFile; staged filename is terminated.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_a_real_shell_link_without_powershell() {
        let folder = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let executable = std::env::current_exe().unwrap();
        let link = folder.path().join("Мультифора.lnk");
        write_shortcut(&link, &executable, None).unwrap();
        let bytes = fs::read(&link).unwrap();
        assert_eq!(&bytes[..4], &0x4cu32.to_le_bytes()); // Shell Link header size
        assert_eq!(&bytes[4..8], &0x00021401u32.to_le_bytes());
        write_shortcut(&link, &executable, None).unwrap();
        assert!(!fs::read(&link).unwrap().is_empty());
    }
}
