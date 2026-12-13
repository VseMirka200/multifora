use std::ffi::{OsStr, OsString};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows_sys::Win32::Graphics::Gdi::{DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) const PAINT_COMBO: u32 = WM_APP + 37;
pub(super) const PRINT_EDIT: u32 = WM_APP + 38;

pub(super) fn style_edit(window: HWND) -> io::Result<()> {
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    if unsafe { SetWindowSubclass(window, Some(edit_proc), 1, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

unsafe extern "system" fn edit_proc(
    window: HWND,
    id: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    tag: usize,
    _: usize,
) -> isize {
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    if id == WM_NCDESTROY {
        unsafe { RemoveWindowSubclass(window, Some(edit_proc), tag) };
    } else if (id == WM_PRINTCLIENT || (id == WM_PRINT && lparam & PRF_CLIENT as isize != 0))
        && unsafe { SendMessageW(GetParent(window), PRINT_EDIT, wparam, window as LPARAM) } != 0
    {
        return 0;
    }
    unsafe { DefSubclassProc(window, id, wparam, lparam) }
}

pub(super) fn style_combo(window: HWND) -> io::Result<()> {
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    if unsafe { SetWindowSubclass(window, Some(combo_proc), 1, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

unsafe extern "system" fn combo_proc(
    window: HWND,
    id: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    tag: usize,
    _: usize,
) -> isize {
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    match id {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(window, &mut paint) };
            if !dc.is_null() {
                let painted = unsafe {
                    SendMessageW(
                        GetParent(window),
                        PAINT_COMBO,
                        dc as WPARAM,
                        window as LPARAM,
                    )
                };
                if painted == 0 {
                    unsafe {
                        DefSubclassProc(window, WM_PRINTCLIENT, dc as WPARAM, PRF_CLIENT as LPARAM)
                    };
                }
            }
            unsafe { EndPaint(window, &paint) };
            return 0;
        }
        WM_PRINTCLIENT => {
            if unsafe { SendMessageW(GetParent(window), PAINT_COMBO, wparam, window as LPARAM) }
                != 0
            {
                return 0;
            }
        }
        WM_ERASEBKGND => return 1,
        WM_NCDESTROY => {
            unsafe { RemoveWindowSubclass(window, Some(combo_proc), tag) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(window, id, wparam, lparam) }
}

pub(super) fn folder_dialog(owner: HWND) -> io::Result<Option<PathBuf>> {
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{
        BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
        SHGetPathFromIDListEx,
    };
    let status = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
    if status < 0 {
        return Err(io::Error::other(format!(
            "Не удалось открыть выбор папки ({status:#x})"
        )));
    }
    let title = wide("Выберите папку с файлами");
    let info = BROWSEINFOW {
        hwndOwner: owner,
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..unsafe { zeroed() }
    };
    let item = unsafe { SHBrowseForFolderW(&info) };
    let result = if item.is_null() {
        Ok(None)
    } else {
        let mut path = vec![0u16; 32768];
        let copied =
            unsafe { SHGetPathFromIDListEx(item, path.as_mut_ptr(), path.len() as u32, 0) };
        unsafe { CoTaskMemFree(item.cast()) };
        if copied == 0 {
            Err(io::Error::other("Выбранная папка недоступна"))
        } else {
            let end = path
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(path.len());
            Ok(Some(PathBuf::from(OsString::from_wide(&path[..end]))))
        }
    };
    unsafe { CoUninitialize() };
    result
}

pub(super) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub(super) fn icon_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    [
        exe.parent()?.join("assets/icon.ico"),
        PathBuf::from("assets/icon.ico"),
    ]
    .into_iter()
    .filter_map(|path| std::path::absolute(path).ok())
    .find(|path| path.is_file())
}

pub(super) struct Icon(HICON);

impl Icon {
    pub fn load() -> Option<Self> {
        let path = icon_path()?;
        let icon = unsafe {
            LoadImageW(
                null_mut(),
                wide(path).as_ptr(),
                IMAGE_ICON,
                0,
                0,
                LR_LOADFROMFILE | LR_DEFAULTSIZE,
            )
        } as HICON;
        (!icon.is_null()).then_some(Self(icon))
    }

    pub fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe { DestroyIcon(self.0) };
    }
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

#[repr(C, align(4))]
struct NameDialog {
    template: DLGTEMPLATE,
    menu_class_title: [u16; 3],
}

struct NameInput<'a> {
    title: &'a str,
    initial: &'a str,
    edit: HWND,
    answer: io::Result<Option<String>>,
}

pub(super) fn prompt_name(owner: HWND, title: &str, initial: &str) -> io::Result<Option<String>> {
    name_dialog(owner, title, initial, Some(name_dialog_proc))
}

fn name_dialog(
    owner: HWND,
    title: &str,
    initial: &str,
    procedure: DLGPROC,
) -> io::Result<Option<String>> {
    let template = NameDialog {
        template: DLGTEMPLATE {
            style: WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_MODALFRAME | DS_CENTER) as u32,
            dwExtendedStyle: 0,
            cdit: 0,
            x: 0,
            y: 0,
            cx: 205,
            cy: 68,
        },
        menu_class_title: [0; 3],
    };
    let mut input = NameInput {
        title,
        initial,
        edit: null_mut(),
        answer: Ok(None),
    };
    let result = unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(null()),
            &template.template,
            owner,
            procedure,
            &mut input as *mut NameInput<'_> as LPARAM,
        )
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    input.answer
}

unsafe extern "system" fn name_dialog_proc(
    window: HWND,
    id: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETSEL};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;

    if id == WM_INITDIALOG {
        let Some(input) = (unsafe { (lparam as *mut NameInput<'_>).as_mut() }) else {
            return 0;
        };
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, lparam) };
        set_text(window, input.title);
        let setup = (|| {
            let label = create(window, 0, "STATIC", "Название шаблона", 0)?;
            input.edit = create(
                window,
                101,
                "EDIT",
                input.initial,
                WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            )?;
            let accept = create(
                window,
                IDOK as u16,
                "BUTTON",
                "Сохранить",
                WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            )?;
            let cancel = create(window, IDCANCEL as u16, "BUTTON", "Отмена", WS_TABSTOP)?;
            let mut area = RECT::default();
            unsafe {
                GetClientRect(window, &mut area);
                let width = area.right;
                let unit = (area.bottom / 7).max(10);
                MoveWindow(label, 10, 5, width - 20, unit + 2, 1);
                MoveWindow(input.edit, 10, unit + 9, width - 20, unit * 2 - 4, 1);
                MoveWindow(
                    accept,
                    width / 2 - 90,
                    area.bottom - unit * 2 - 5,
                    85,
                    unit * 2 - 3,
                    1,
                );
                MoveWindow(
                    cancel,
                    width / 2 + 5,
                    area.bottom - unit * 2 - 5,
                    85,
                    unit * 2 - 3,
                    1,
                );
            }
            send(input.edit, EM_SETLIMITTEXT, 120, 0);
            send(input.edit, EM_SETSEL, 0, -1);
            unsafe { SetFocus(input.edit) };
            Ok(())
        })();
        if let Err(error) = setup {
            input.answer = Err(error);
            unsafe { EndDialog(window, 0) };
        }
        return 0;
    }
    if id == WM_CLOSE || (id == WM_COMMAND && wparam as u16 == IDCANCEL as u16) {
        unsafe { EndDialog(window, 0) };
        return 1;
    }
    if id == WM_COMMAND && wparam as u16 == IDOK as u16 {
        let pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut NameInput<'_>;
        if let Some(input) = unsafe { pointer.as_mut() } {
            input.answer = Ok(Some(text(input.edit)));
        }
        unsafe { EndDialog(window, 1) };
        return 1;
    }
    0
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

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" fn accept_initial_name(
        window: HWND,
        id: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> isize {
        let result = unsafe { name_dialog_proc(window, id, wparam, lparam) };
        if id == WM_INITDIALOG {
            send(window, WM_COMMAND, IDOK as WPARAM, 0);
        }
        result
    }

    #[test]
    fn template_prompt_accepts_unicode_in_the_native_dialog() {
        let response = name_dialog(
            null_mut(),
            "Название шаблона",
            "Архив за год",
            Some(accept_initial_name),
        )
        .unwrap();
        assert_eq!(response.as_deref(), Some("Архив за год"));
    }
}
