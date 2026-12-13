mod appearance;
mod instance;
mod jobs;
mod native;
mod pages;
mod preview;
mod profile;
mod queue;
mod shell;
mod templates;

use jobs::{Active, Event, Job};
use multifora::craft::{Folder, MergeFormat, PdfMethod};
use multifora::formats::{self, Family};
use multifora::rename::{Case, Rule, Template};
use multifora::updates;
use native::{create, message, send, set_text, text, wide};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use templates::NumberingMode;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_ERASE,
    RDW_INVALIDATE, RedrawWindow, ScreenToClient,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::SS_OWNERDRAW;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_REPLACESEL, EM_SCROLLCARET, EM_SETCUEBANNER, EM_SETSEL, LVN_BEGINDRAG,
    LVN_ITEMCHANGED, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, NMLISTVIEW, ODT_BUTTON, ODT_COMBOBOX,
    ODT_LISTBOX, ODT_STATIC,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetCapture, GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetCapture,
    SetFocus, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_F1, VK_F5, VK_F6, VK_F7, VK_F8, VK_LEFT,
    VK_RIGHT,
};
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ADD: u16 = 101;
const REMOVE: u16 = 102;
const CLEAR: u16 = 103;
const UP: u16 = 104;
const DOWN: u16 = 105;
const MODE: u16 = 107;
const PREVIEW: u16 = 108;
const EXECUTE: u16 = 109;
const CANCEL: u16 = 110;
const OPEN: u16 = 111;
const ENGINES: u16 = 112;
const HELP: u16 = 113;
const TEMPLATES: u16 = 114;
const SAVE_TEMPLATE: u16 = 115;
const REGISTER_MENU: u16 = 116;
const UNREGISTER_MENU: u16 = 117;
const DESKTOP_SHORTCUT: u16 = 118;
const START_SHORTCUT: u16 = 119;
const RETRY: u16 = 120;
const SEARCH: u16 = 121;
const CATEGORY: u16 = 122;
const FILE_QUEUE: u16 = 123;
const IMPORT_TEMPLATES: u16 = 124;
const EXPORT_TEMPLATES: u16 = 125;
const PAGE_GRID: u16 = 126;
const PREVIOUS_PAGE: u16 = 127;
const NEXT_PAGE: u16 = 128;
const SELECT_PAGES: u16 = 129;
const CHECK_UPDATE: u16 = 132;
const AUTO_UPDATE_CHECK: u16 = 133;
const OPERATION_TABS: [u16; 4] = [134, 135, 136, 137];
const THEME_SYSTEM: u16 = 138;
const THEME_LIGHT: u16 = 139;
const THEME_DARK: u16 = 140;
const FOCUS_SEARCH: u16 = 141;
const SELECT_VISIBLE: u16 = 142;
const OPEN_FOLDER: u16 = 143;
const RENAME_TEMPLATE: u16 = 144;
const REMOVE_TEMPLATE: u16 = 145;
const AUTO_CLEAR: u16 = 146;
const CLEAR_BY_OPERATION: [(u16, &str, &str); 3] = [
    (147, "rename", "После переименования"),
    (148, "convert", "После конвертации"),
    (149, "compress", "После сжатия"),
];
const SOURCE_FORMAT: u16 = 150;
const TARGET_FORMAT: u16 = 151;
const ADD_FOLDER: u16 = 152;
const SETTINGS: u16 = 153;
const DETAILS: u16 = 154;
const QUEUE_ACTIONS: u16 = 155;
const RULE_FIELD: u16 = 160;
const SELECT_HEADER: u16 = 157;
const EXTENSIONS: u16 = 158;
const NUMBERING_TABS: [(u16, NumberingMode, &str); 3] = [
    (170, NumberingMode::Simple, "Простая"),
    (171, NumberingMode::Prefix, "С префиксом"),
    (172, NumberingMode::Date, "С датой"),
];
const NUMBER_EDIT: u16 = 173;
const DATE_FORMATS: [(u16, &str, &str); 2] =
    [(176, "2024-01-15", "ymd"), (177, "15-01-2024", "dmy")];
const DEFAULT_NUMBERS: [&str; 3] = ["1", "1", "3"];
const AUTO_SOURCE: &str = "Все подходящие форматы";
const TAB_LABELS: [&str; 4] = ["Переименование", "Конвертация", "Объединение", "Сжатие"];
const MIN_WIDTH: i32 = 773;
const MIN_HEIGHT: i32 = 565;

macro_rules! icon {
    ($name:literal) => {
        include_str!(concat!("../assets/ui/icons/light/", $name, ".svg"))
    };
}

const ICONS: &[(u16, &str)] = &[
    (ADD, icon!("add-file")),
    (ADD_FOLDER, icon!("add-folder")),
    (REMOVE, icon!("remove")),
    (CLEAR, icon!("clear-selection")),
    (HELP, icon!("guide")),
    (SAVE_TEMPLATE, icon!("save")),
    (OPEN, icon!("document")),
    (OPEN_FOLDER, icon!("choose-folder")),
    (DETAILS, icon!("help")),
    (ENGINES, icon!("settings")),
    (OPERATION_TABS[0], icon!("rename")),
    (OPERATION_TABS[1], icon!("convert")),
    (OPERATION_TABS[2], icon!("merge")),
    (OPERATION_TABS[3], icon!("compress")),
];
const GRID_BUTTONS: [u16; 2] = [PREVIOUS_PAGE, NEXT_PAGE];
const RENAME_MODES: &[&str] = &[
    "Пользовательский шаблон",
    "Добавить текст в начало",
    "Добавить текст в конец",
    "Удалить с начала",
    "Удалить с конца",
    "Удалить текст",
    "Заменить текст",
    "Регистр",
    "Нумерация",
    "Дата",
];
const CONVERT_MODES: &[&str] = &["Авто", "Документы", "Презентации", "Таблицы", "Изображения"];
const MERGE_MODES: &[&str] = &["PDF", "DOCX"];
const COMPRESS_MODES: &[&str] = &[
    "PDF — авто",
    "PDF — максимум",
    "PDF — сохранить качество",
    "PDF — оптимизация",
    "Изображения",
];

struct App {
    window: HWND,
    controls: BTreeMap<u16, HWND>,
    buttons: Vec<HWND>,
    queue_menu: Menu,
    pages: pages::Pages,
    style: appearance::Style,
    operation: usize,
    queue: HWND,
    log: HWND,
    count: HWND,
    rule_label: HWND,
    queue_header: HWND,
    empty_queue: HWND,
    show_details: bool,
    preview_dirty: Cell<bool>,
    proposed_names: BTreeMap<PathBuf, String>,
    numbering: NumberingMode,
    number_fields: [HWND; 3],
    number_labels: [HWND; 3],
    number_options: [String; 3],
    number_values: [[String; 3]; 3],
    plain_prefix: String,
    grid: preview::Grid,
    labels: [HWND; 3],
    parameters: [HWND; 3],
    files: Vec<PathBuf>,
    visible: Vec<usize>,
    marked: BTreeSet<PathBuf>,
    output: Option<PathBuf>,
    active: Option<Active>,
    clear_scope: Option<BTreeSet<PathBuf>>,
    update: Option<UpdateAction>,
    retry: Option<Box<Job>>,
    closing: bool,
    profile: profile::Profile,
    entries: Vec<(i32, i32, i32, i32, HWND)>,
}

struct WindowState {
    app: RefCell<App>,
    incoming: RefCell<Vec<PathBuf>>,
}

enum UpdateAction {
    Available(updates::Release),
    Installer(updates::Installer),
}

struct Menu(HMENU);

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe { DestroyMenu(self.0) };
    }
}

impl App {
    fn new(window: HWND) -> io::Result<Self> {
        let queue_menu = menu_items(&[
            (REMOVE, "Убрать выбранные"),
            (CLEAR, "Очистить очередь"),
            (UP, "Выше"),
            (DOWN, "Ниже"),
            (RETRY, "Повторить операцию"),
        ])?;
        append_menu(
            queue_menu.0,
            "Шаблоны",
            &[
                (IMPORT_TEMPLATES, "Импортировать шаблоны JSON"),
                (EXPORT_TEMPLATES, "Экспортировать шаблоны JSON"),
                (RENAME_TEMPLATE, "Переименовать выбранный шаблон"),
                (REMOVE_TEMPLATE, "Удалить выбранный шаблон"),
            ],
        )?;
        let profile = profile::Profile::load();
        let dpi = unsafe { GetDpiForWindow(window) }.max(96);
        let mut style = appearance::Style::new(profile.theme(), dpi)?;
        style.load_icons(ICONS);
        let mut controls = BTreeMap::new();
        let mut entries = Vec::new();
        let mut button_handles = Vec::new();
        let buttons = [
            (ADD, "Добавить файлы", 12, 164, 168),
            (ADD_FOLDER, "Добавить папку", 186, 164, 148),
            (QUEUE_ACTIONS, "Действия", 340, 164, 92),
            (SAVE_TEMPLATE, "Сохранить шаблон", 20, 118, 206),
            (PREVIEW, "Предпросмотр", 438, 164, 162),
            (CANCEL, "Отмена", 606, 164, 67),
            (RETRY, "Повторить", 679, 164, 76),
            (OPEN, "Открыть", 0, 0, 0),
            (OPEN_FOLDER, "Папка результата", 0, 0, 0),
            (DETAILS, "Подробности", 0, 0, 0),
            (EXECUTE, "Выполнить", 0, 0, 0),
            (SETTINGS, "Настройки", 0, 0, 0),
            (HELP, "Справка", 0, 0, 0),
        ];
        for (index, label, x, y, width) in buttons {
            let control = create(
                window,
                index,
                "BUTTON",
                label,
                WS_TABSTOP | BS_OWNERDRAW as u32,
            )?;
            button_handles.push(control);
            controls.insert(index, control);
            if width > 0 {
                entries.push((x, y, width, 28, control));
            }
        }
        for (index, (id, label)) in OPERATION_TABS.into_iter().zip(TAB_LABELS).enumerate() {
            let control = create(
                window,
                id,
                "BUTTON",
                label,
                WS_TABSTOP | BS_OWNERDRAW as u32,
            )?;
            button_handles.push(control);
            controls.insert(id, control);
            let (x, width) = [(12, 155), (173, 132), (401, 132), (311, 84)][index];
            entries.push((x, 1, width, 32, control));
        }
        for (id, label) in NUMBERING_TABS
            .map(|(id, _, label)| (id, label))
            .into_iter()
            .chain(DATE_FORMATS.map(|(id, label, _)| (id, label)))
        {
            let control = create(
                window,
                id,
                "BUTTON",
                label,
                WS_TABSTOP | BS_OWNERDRAW as u32,
            )?;
            button_handles.push(control);
            controls.insert(id, control);
        }
        for (id, label) in [
            (PREVIOUS_PAGE, "← Переместить"),
            (NEXT_PAGE, "Переместить →"),
        ] {
            let control = create(
                window,
                id,
                "BUTTON",
                label,
                WS_TABSTOP | BS_OWNERDRAW as u32,
            )?;
            button_handles.push(control);
            unsafe { ShowWindow(control, SW_HIDE) };
            controls.insert(id, control);
        }
        let grid = preview::Grid::new(window, PAGE_GRID)?;
        for (id, x, y, width) in [
            (MODE, 20, 61, 206),
            (TEMPLATES, 20, 90, 206),
            (EXTENSIONS, 12, 200, 128),
            (CATEGORY, 146, 200, 104),
            (SOURCE_FORMAT, 409, 52, 220),
            (TARGET_FORMAT, 409, 82, 220),
        ] {
            let control = create(
                window,
                id,
                "COMBOBOX",
                "",
                WS_TABSTOP
                    | WS_VSCROLL
                    | (CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32,
            )?;
            native::style_combo(control)?;
            controls.insert(id, control);
            entries.push((x, y, width, 260, control));
        }
        combo(controls[&CATEGORY], queue::CATEGORIES);
        let search = create(
            window,
            SEARCH,
            "EDIT",
            "",
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
        )?;
        send(
            search,
            EM_SETCUEBANNER,
            1,
            wide("Поиск по имени файла").as_ptr() as LPARAM,
        );
        controls.insert(SEARCH, search);
        let count = create(window, 0, "STATIC", "", 0)?;
        let rule_label = create(window, 0, "STATIC", "Правило", 0)?;
        entries.push((21, 42, 205, 18, rule_label));
        let queue_header = create(
            window,
            SELECT_HEADER,
            "STATIC",
            "",
            SS_OWNERDRAW | windows_sys::Win32::System::SystemServices::SS_NOTIFY,
        )?;
        let empty_queue = create(window, 0, "STATIC", "", SS_OWNERDRAW)?;
        let mut labels = [null_mut(); 3];
        let mut parameters = [null_mut(); 3];
        let mut number_fields = [null_mut(); 3];
        let mut number_labels = [null_mut(); 3];
        for index in 0..3 {
            labels[index] = create(window, 0, "STATIC", "", 0)?;
            parameters[index] = create(
                window,
                RULE_FIELD + index as u16,
                "EDIT",
                "",
                WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            )?;
            number_labels[index] =
                create(window, 0, "STATIC", ["Начало", "Шаг", "Цифры"][index], 0)?;
            number_fields[index] = create(
                window,
                NUMBER_EDIT + index as u16,
                "EDIT",
                DEFAULT_NUMBERS[index],
                WS_TABSTOP | WS_BORDER | (ES_AUTOHSCROLL | ES_NUMBER) as u32,
            )?;
        }
        let queue = create(
            window,
            FILE_QUEUE,
            "LISTBOX",
            "",
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | (LBS_MULTIPLESEL
                    | LBS_NOTIFY
                    | LBS_OWNERDRAWFIXED
                    | LBS_HASSTRINGS
                    | LBS_NOINTEGRALHEIGHT) as u32,
        )?;
        for edit in parameters.into_iter().chain(number_fields).chain([search]) {
            native::style_edit(edit)?;
        }
        let log = create(
            window,
            0,
            "EDIT",
            "",
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | ES_MULTILINE as u32
                | ES_READONLY as u32
                | ES_AUTOVSCROLL as u32,
        )?;
        let mut app = Self {
            window,
            queue_menu,
            pages: pages::Pages::new(window)?,
            buttons: button_handles,
            style,
            operation: profile.operation(),
            controls,
            queue,
            log,
            count,
            rule_label,
            queue_header,
            empty_queue,
            show_details: false,
            preview_dirty: Cell::new(true),
            proposed_names: BTreeMap::new(),
            numbering: NumberingMode::Simple,
            number_fields,
            number_labels,
            number_options: ["_".to_owned(), "фото_".to_owned(), "ymd".to_owned()],
            number_values: std::array::from_fn(|_| DEFAULT_NUMBERS.map(str::to_owned)),
            plain_prefix: String::new(),
            grid,
            labels,
            parameters,
            files: Vec::new(),
            visible: Vec::new(),
            marked: BTreeSet::new(),
            output: None,
            active: None,
            clear_scope: None,
            update: None,
            retry: None,
            closing: false,
            profile,
            entries,
        };
        app.apply_style();
        app.operation_changed();
        unsafe {
            EnableWindow(app.controls[&OPEN], 0);
            EnableWindow(app.controls[&OPEN_FOLDER], 0);
            ShowWindow(app.log, SW_HIDE);
        }
        Ok(app)
    }

    fn apply_style(&self) {
        let controls = self
            .controls
            .values()
            .copied()
            .chain(self.labels)
            .chain(self.parameters)
            .chain(self.number_fields)
            .chain(self.number_labels)
            .chain(self.pages.controls())
            .chain([
                self.queue,
                self.log,
                self.count,
                self.rule_label,
                self.queue_header,
                self.empty_queue,
                self.grid.window,
                self.grid.caption,
            ]);
        self.style.fonts(controls, self.log, self.count);
        self.style.thumbnail_colors(self.grid.window);
        send(self.queue, LB_SETITEMHEIGHT, 0, self.style.px(32) as LPARAM);
        for id in [
            MODE,
            TEMPLATES,
            CATEGORY,
            EXTENSIONS,
            SOURCE_FORMAT,
            TARGET_FORMAT,
        ] {
            send(
                self.controls[&id],
                CB_SETITEMHEIGHT,
                0,
                self.style.px(28) as LPARAM,
            );
            send(
                self.controls[&id],
                CB_SETITEMHEIGHT,
                usize::MAX,
                self.style.px(24) as LPARAM,
            );
        }
        self.style.chrome(self.window);
        unsafe {
            RedrawWindow(
                self.window,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
    }

    fn change_style(&mut self, mode: appearance::Mode, dpi: u32) -> io::Result<()> {
        let mut style = appearance::Style::new(mode, dpi)?;
        style.load_icons(ICONS);
        let previous = std::mem::replace(&mut self.style, style);
        self.apply_style();
        self.layout();
        drop(previous);
        Ok(())
    }

    fn draw(&self, item: &DRAWITEMSTRUCT) {
        match item.CtlType {
            ODT_BUTTON => {
                let id = item.CtlID as u16;
                let role = if id == EXECUTE || id == ADD {
                    appearance::Role::Primary
                } else if matches!(id, SETTINGS | HELP) {
                    appearance::Role::Tab(self.pages.selected(id))
                } else if let Some(index) = OPERATION_TABS.iter().position(|&tab| tab == id) {
                    appearance::Role::Tab(!self.pages.active() && index == self.operation)
                } else if let Some((_, mode, _)) =
                    NUMBERING_TABS.iter().find(|&&(number, _, _)| number == id)
                {
                    appearance::Role::Choice(self.numbering == *mode)
                } else if let Some((_, _, format)) =
                    DATE_FORMATS.iter().find(|&&(control, _, _)| control == id)
                {
                    appearance::Role::Choice(self.number_options[2] == *format)
                } else {
                    self.pages
                        .role(id, self)
                        .unwrap_or(appearance::Role::Normal)
                };
                self.style.button(item, role);
            }
            ODT_LISTBOX if item.hwndItem == self.queue => {
                let row = item.itemID as usize;
                let file = self
                    .visible
                    .get(row)
                    .and_then(|&index| self.files.get(index));
                let name = file
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy())
                    .unwrap_or_default();
                let proposed = file
                    .and_then(|path| self.proposed_names.get(path))
                    .map_or("", String::as_str);
                let extension = file
                    .and_then(|path| path.extension())
                    .map(|extension| extension.to_string_lossy().to_uppercase())
                    .unwrap_or_default();
                let folder = file
                    .and_then(|path| path.parent())
                    .map(Path::to_string_lossy)
                    .unwrap_or_default();
                let columns = if self.operation() == 0 {
                    [&*name, proposed, &extension]
                } else {
                    [&*name, &extension, &*folder]
                };
                self.style.queue_row(
                    item,
                    columns,
                    file.is_some_and(|file| self.marked.contains(file)),
                    false,
                    self.has_page_grid(),
                );
            }
            ODT_COMBOBOX => {
                self.style
                    .row(item, &combo_label(item.hwndItem, item.itemID), None, false)
            }
            ODT_STATIC if item.hwndItem == self.queue_header => {
                self.style.queue_row(
                    item,
                    if self.operation() == 0 {
                        ["Старое имя", "Новое имя", "Тип файла"]
                    } else if self.has_page_grid() {
                        ["Исходные документы", "Формат", ""]
                    } else {
                        ["Имя файла", "Тип файла", "Исходная папка"]
                    },
                    !self.visible.is_empty()
                        && self
                            .visible
                            .iter()
                            .all(|&index| self.marked.contains(&self.files[index])),
                    true,
                    self.has_page_grid(),
                );
            }
            ODT_STATIC if item.hwndItem == self.empty_queue => {
                self.style.empty_queue(item, !self.files.is_empty());
            }
            _ => {}
        }
    }

    fn layout(&self) {
        let mut rect = RECT::default();
        unsafe { GetClientRect(self.window, &mut rect) };
        let px = |value| self.style.px(value);
        let width = (rect.right - px(24)).max(0);
        let place = |control, x, y, w: i32, h: i32| unsafe {
            MoveWindow(control, x, y, w.max(0), h.max(0), 0);
        };
        for &(x, y, w, h, control) in &self.entries {
            let y = if self.has_page_grid() && matches!(y, 164 | 200) {
                y - 54
            } else {
                y
            };
            place(control, px(x), px(y), px(w), px(h));
        }
        place(
            self.controls[&SETTINGS],
            rect.right - px(206),
            px(1),
            px(104),
            px(32),
        );
        place(
            self.controls[&HELP],
            rect.right - px(99),
            px(1),
            px(87),
            px(32),
        );
        for index in 0..3 {
            let y = 52 + index as i32 * 30;
            place(self.labels[index], px(242), px(y + 4), px(162), px(23));
            place(
                self.parameters[index],
                px(409),
                px(y),
                rect.right - px(433),
                px(27),
            );
        }
        if self.is_numbering() {
            let start = px(403);
            let end = rect.right - px(21);
            let column = ((end - start - px(12)) / 3).max(0);
            place(self.controls[&MODE], px(20), px(61), px(371), px(260));
            for (index, (id, _, _)) in NUMBERING_TABS.iter().enumerate() {
                place(
                    self.controls[id],
                    px(20 + index as i32 * 103),
                    px(91),
                    px(98),
                    px(27),
                );
            }
            place(self.controls[&TEMPLATES], px(20), px(121), px(198), px(260));
            place(
                self.controls[&SAVE_TEMPLATE],
                px(225),
                px(121),
                px(166),
                px(27),
            );
            place(self.labels[1], start, px(43), end - start, px(18));
            place(self.parameters[1], start, px(62), end - start, px(26));
            for (index, (id, _, _)) in DATE_FORMATS.into_iter().enumerate() {
                place(
                    self.controls[&id],
                    start + px(index as i32 * 123),
                    px(62),
                    px(117),
                    px(26),
                );
            }
            for index in 0..3 {
                let x = start + (column + px(6)) * index as i32;
                place(self.number_labels[index], x, px(94), column, px(18));
                place(self.number_fields[index], x, px(113), column, px(28));
            }
        }
        place(
            self.controls[&SEARCH],
            px(256),
            px(if self.has_page_grid() { 146 } else { 200 }),
            rect.right - px(268),
            px(28),
        );
        let queue_width = if self.has_page_grid() {
            width * 29 / 100
        } else {
            width
        };
        let footer = rect.bottom - px(45);
        let info = footer - px(22);
        let log_height = if self.show_details {
            ((info - px(236)) / 3).clamp(px(54), px(160))
        } else {
            0
        };
        let list_bottom = info - log_height - px(8);
        let list_top = px(if self.has_page_grid() { 183 } else { 237 });
        let header_height = px(30);
        place(
            self.queue_header,
            px(12),
            list_top,
            queue_width,
            header_height,
        );
        place(
            self.queue,
            px(12),
            list_top + header_height,
            queue_width,
            list_bottom - list_top - header_height,
        );
        place(
            self.empty_queue,
            px(12),
            list_top,
            queue_width,
            list_bottom - list_top,
        );
        place(
            self.log,
            px(12),
            list_bottom + px(4),
            queue_width,
            log_height,
        );
        place(self.count, px(15), info, width, px(19));
        let gaps = px(6);
        let slot = (width - gaps * 3) / 4;
        for (index, id) in [OPEN, OPEN_FOLDER, DETAILS, EXECUTE]
            .into_iter()
            .enumerate()
        {
            let x = px(12) + (slot + gaps) * index as i32;
            place(
                self.controls[&id],
                x,
                footer,
                if index < 3 {
                    slot
                } else {
                    rect.right - px(12) - x
                },
                px(33),
            );
        }
        if self.has_page_grid() {
            let x = px(12) + queue_width + px(10);
            let available = rect.right - px(12) - x;
            place(self.grid.caption, x, list_top + px(31), available, px(26));
            for (index, id) in GRID_BUTTONS.into_iter().enumerate() {
                place(
                    self.controls[&id],
                    rect.right - px(254 - index as i32 * 123),
                    list_top,
                    px(119),
                    px(27),
                );
            }
            place(
                self.grid.window,
                x,
                list_top + px(57),
                available,
                list_bottom - list_top - px(57),
            );
            self.grid.resize(&self.style, available);
        }
        self.pages.layout(&self.style, &rect, self.active.is_some());
        unsafe {
            RedrawWindow(
                self.window,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
    }

    fn paint_background(&self, dc: HDC) {
        let mut area = RECT::default();
        unsafe { GetClientRect(self.window, &mut area) };
        let px = |value| self.style.px(value);
        let card = RECT {
            left: px(12),
            top: px(40),
            right: area.right - px(12),
            bottom: px(if self.has_page_grid() { 101 } else { 155 }),
        };
        let card = if self.pages.active() {
            self.pages.sidebar(&area, &self.style)
        } else {
            Some(card)
        };
        self.style.erase(dc, &area, card.as_ref());
    }

    fn open_page(&mut self, id: u16) {
        let workspace = self
            .controls
            .iter()
            .filter_map(|(&id, &control)| {
                (!OPERATION_TABS.contains(&id) && !matches!(id, SETTINGS | HELP)).then_some(control)
            })
            .chain(self.labels)
            .chain(self.parameters)
            .chain(self.number_fields)
            .chain(self.number_labels)
            .chain([
                self.rule_label,
                self.log,
                self.count,
                self.queue,
                self.queue_header,
                self.empty_queue,
                self.grid.window,
                self.grid.caption,
            ]);
        self.pages.open(id, workspace);
        self.update_buttons();
        self.layout();
    }

    fn close_page(&mut self) {
        if self.pages.active() {
            self.pages.close();
            self.refresh_queue();
            self.layout();
        }
    }

    fn operation(&self) -> usize {
        self.operation
    }

    fn mode(&self) -> usize {
        selected(self.controls[&MODE])
    }

    fn operation_changed(&mut self) {
        let operation = self.operation();
        set_text(
            self.controls[&PREVIEW],
            if operation == 2 {
                "Обновить страницы"
            } else {
                "Предпросмотр"
            },
        );
        set_text(
            self.controls[&EXECUTE],
            ["Переименовать", "Конвертировать", "Объединить", "Сжать"][operation],
        );
        set_text(
            self.rule_label,
            ["Правило", "Тип файлов", "Формат результата", "Метод"][operation],
        );
        combo(
            self.controls[&MODE],
            match operation {
                1 => CONVERT_MODES,
                2 => MERGE_MODES,
                3 => COMPRESS_MODES,
                _ => RENAME_MODES,
            },
        );
        self.refresh_templates();
        self.mode_changed();
        self.refresh_grid(false);
        self.update_buttons();
        unsafe { InvalidateRect(self.queue_header, null(), 0) };
        for id in OPERATION_TABS {
            unsafe { InvalidateRect(self.controls[&id], null(), 0) };
        }
    }

    fn refresh_templates(&self) {
        let names = self.profile.template_names();
        let choices: Vec<&str> = std::iter::once("Сохранённые шаблоны")
            .chain(names.iter().map(String::as_str))
            .collect();
        combo(self.controls[&TEMPLATES], &choices);
    }

    fn select_template(&self, name: &str) {
        if let Some(index) = self
            .profile
            .template_names()
            .iter()
            .position(|title| title == name)
        {
            send(self.controls[&TEMPLATES], CB_SETCURSEL, index + 1, 0);
        }
    }

    fn selected_template(&self) -> Option<String> {
        if self.operation() != 0 {
            return None;
        }
        let index = selected(self.controls[&TEMPLATES]).checked_sub(1)?;
        self.profile.template_names().into_iter().nth(index)
    }

    fn save_template(&mut self) -> io::Result<()> {
        if self.operation() != 0 {
            return Ok(());
        }
        let fields = self.parameters.map(text);
        let entry = templates::capture(&self.rule(&fields)?, &fields[0])?;
        let suggestion = self
            .selected_template()
            .unwrap_or_else(|| format!("Мой шаблон {}", self.profile.template_names().len() + 1));
        let Some(name) = native::prompt_name(self.window, "Сохранить шаблон", &suggestion)?
        else {
            return Ok(());
        };
        let name = templates::name(&name)?;
        let replace = if let Some(existing) = self.profile.matching_template(name) {
            if !self.confirm(&format!("Обновить шаблон «{existing}»?")) {
                return Ok(());
            }
            true
        } else {
            false
        };
        let title = self.profile.store_template(name, entry, replace)?;
        self.refresh_templates();
        self.select_template(&title);
        self.append(&format!("Сохранён шаблон «{title}»"));
        Ok(())
    }

    fn is_numbering(&self) -> bool {
        self.operation() == 0 && self.mode() == 8
    }

    fn numbering_index(&self) -> usize {
        match self.numbering {
            NumberingMode::Simple => 0,
            NumberingMode::Prefix => 1,
            NumberingMode::Date => 2,
        }
    }

    fn show_numbering(&self) {
        let visible = self.is_numbering();
        let dated = visible && self.numbering == NumberingMode::Date;
        let show = if visible { SW_SHOW } else { SW_HIDE };
        for control in self
            .number_fields
            .into_iter()
            .chain(self.number_labels)
            .chain(NUMBERING_TABS.map(|(id, _, _)| self.controls[&id]))
        {
            unsafe { ShowWindow(control, show) };
        }
        for (id, _, _) in DATE_FORMATS {
            let control = self.controls[&id];
            unsafe {
                ShowWindow(control, if dated { SW_SHOW } else { SW_HIDE });
                InvalidateRect(control, null(), 0);
            }
        }
        if visible {
            set_text(
                self.labels[1],
                ["Разделитель", "Префикс", "Формат даты"][self.numbering_index()],
            );
            set_text(
                self.parameters[1],
                &self.number_options[self.numbering_index()],
            );
            unsafe { ShowWindow(self.parameters[1], if dated { SW_HIDE } else { SW_SHOW }) };
            for (field, value) in self
                .number_fields
                .into_iter()
                .zip(&self.number_values[self.numbering_index()])
            {
                set_text(field, value);
            }
            for (id, _, _) in NUMBERING_TABS {
                unsafe { InvalidateRect(self.controls[&id], null(), 0) };
            }
        }
    }

    fn manage_template(&mut self, command: u16) -> io::Result<()> {
        let selected = self.selected_template().ok_or_else(|| {
            io::Error::other("Выберите сохранённый шаблон на вкладке переименования")
        })?;
        if command == RENAME_TEMPLATE {
            if let Some(name) = native::prompt_name(self.window, "Переименовать шаблон", &selected)?
            {
                let name = self.profile.rename_template(&selected, &name)?;
                self.refresh_templates();
                self.select_template(&name);
                self.append(&format!("Шаблон переименован в «{name}»"));
            }
        } else if self.confirm(&format!("Удалить шаблон «{selected}»?")) {
            self.profile.remove_template(&selected)?;
            self.refresh_templates();
            self.append(&format!("Шаблон «{selected}» удалён"));
        }
        Ok(())
    }

    fn mode_changed(&self) {
        self.preview_dirty.set(true);
        let (labels, defaults) = match (self.operation(), self.mode()) {
            (0, 0) => (["Маска имени", "", ""], ["{num:03d}_{name}", "", ""]),
            (0, 1 | 2) => (["Текст", "", ""], ["", "", ""]),
            (0, 3 | 4) => (["Число символов", "", ""], ["1", "", ""]),
            (0, 5) => (["Удалить текст", "", ""], ["", "", ""]),
            (0, 6) => (["Найти", "Заменить на", ""], ["", "", ""]),
            (0, 7) => (
                ["lower / upper / title / sentence / swap", "", ""],
                ["lower", "", ""],
            ),
            (0, 8) => (["", "Разделитель", ""], ["", "", ""]),
            (0, _) => (["ymd / dmy", "", ""], ["ymd", "", ""]),
            (1, _) => (
                [
                    "Исходный формат",
                    "Целевой формат",
                    "Папка / рядом / подпапка",
                ],
                ["", "", "подпапка"],
            ),
            (2, _) => (["", "", ""], ["", "", ""]),
            (3, 4) => (
                ["Качество JPEG и WebP, %", "Папка / рядом / заменить", ""],
                ["65", "рядом", ""],
            ),
            _ => (["", "Папка / рядом / заменить", ""], ["", "рядом", ""]),
        };
        for index in 0..3 {
            set_text(self.labels[index], labels[index]);
            set_text(self.parameters[index], defaults[index]);
            unsafe {
                ShowWindow(
                    self.parameters[index],
                    if labels[index].is_empty() || (self.operation() == 1 && index < 2) {
                        SW_HIDE
                    } else {
                        SW_SHOW
                    },
                );
                ShowWindow(
                    self.labels[index],
                    if labels[index].is_empty() {
                        SW_HIDE
                    } else {
                        SW_SHOW
                    },
                );
            }
        }
        for id in [SOURCE_FORMAT, TARGET_FORMAT] {
            unsafe {
                ShowWindow(
                    self.controls[&id],
                    if self.operation() == 1 {
                        SW_SHOW
                    } else {
                        SW_HIDE
                    },
                )
            };
        }
        if self.operation() == 1 {
            set_text(self.parameters[2], &self.profile.conversion_folder());
            self.refresh_formats();
        } else if self.operation() == 3 && self.mode() == 4 {
            set_text(self.parameters[1], &self.profile.compression_folder());
        }
        self.update_buttons();
        self.show_numbering();
        self.layout();
    }

    fn update_buttons(&self) {
        let ready = i32::from(self.active.is_none());
        let operations = [
            ADD,
            ADD_FOLDER,
            QUEUE_ACTIONS,
            MODE,
            EXECUTE,
            SEARCH,
            CATEGORY,
            EXTENSIONS,
            SOURCE_FORMAT,
            TARGET_FORMAT,
        ];
        for index in operations {
            unsafe { EnableWindow(self.controls[&index], ready) };
        }
        for id in OPERATION_TABS {
            unsafe {
                EnableWindow(
                    self.controls[&id],
                    ready.max(i32::from(self.pages.active())),
                )
            };
        }
        if self.pages.active() {
            self.layout();
            return;
        }
        for parameter in self.parameters {
            unsafe { EnableWindow(parameter, ready) };
        }
        for control in self
            .number_fields
            .into_iter()
            .chain(NUMBERING_TABS.map(|(id, _, _)| self.controls[&id]))
            .chain(DATE_FORMATS.map(|(id, _, _)| self.controls[&id]))
        {
            unsafe { EnableWindow(control, ready) };
        }
        let rename = self.operation() == 0;
        let has_files = !self.visible.is_empty();
        let can_cancel = ready == 0 || self.grid.loading();
        unsafe {
            EnableWindow(
                self.controls[&EXECUTE],
                ready * i32::from(self.can_execute()),
            );
            ShowWindow(
                self.controls[&TEMPLATES],
                if rename { SW_SHOW } else { SW_HIDE },
            );
            ShowWindow(
                self.controls[&SAVE_TEMPLATE],
                if rename { SW_SHOW } else { SW_HIDE },
            );
            ShowWindow(
                self.controls[&CANCEL],
                if can_cancel { SW_SHOW } else { SW_HIDE },
            );
            ShowWindow(
                self.controls[&RETRY],
                if self.retry.is_some() && ready != 0 {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
            EnableWindow(
                self.controls[&PREVIEW],
                ready
                    * i32::from(
                        has_files
                            && (self.operation() <= 1
                                || (self.operation() == 2 && self.mode() == 0)),
                    ),
            );
            EnableWindow(self.controls[&TEMPLATES], ready * i32::from(rename));
            EnableWindow(self.controls[&SAVE_TEMPLATE], ready * i32::from(rename));
            EnableWindow(self.controls[&CANCEL], i32::from(can_cancel));
            EnableWindow(
                self.controls[&RETRY],
                ready * i32::from(self.retry.is_some()),
            );
        }
        for id in GRID_BUTTONS {
            unsafe { EnableWindow(self.controls[&id], ready * i32::from(!self.grid.loading())) };
        }
    }
    fn select_visible(&mut self) {
        send(self.queue, LB_SETSEL, 1, -1);
        self.sync_selection();
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if path.is_file() {
                self.add_file(path);
            } else if path.is_dir() {
                match std::fs::read_dir(&path) {
                    Ok(entries) => {
                        let mut files: Vec<_> = entries
                            .flatten()
                            .map(|entry| entry.path())
                            .filter(|file| file.is_file())
                            .collect();
                        files.sort();
                        for file in files {
                            self.add_file(file);
                        }
                    }
                    Err(error) => self.append(&format!("{} — {error}", path.display())),
                }
            }
        }
        self.refresh_queue();
    }

    fn add_file(&mut self, file: PathBuf) {
        let path = std::path::absolute(&file).unwrap_or(file);
        if !self.files.iter().any(|item| {
            item.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase()
        }) {
            self.files.push(path);
        }
    }

    fn refresh_queue(&mut self) {
        let previous_extension = self.selected_format(EXTENSIONS);
        let extensions: BTreeSet<_> = self
            .files
            .iter()
            .filter_map(|path| path.extension().and_then(|extension| extension.to_str()))
            .map(str::to_lowercase)
            .collect();
        let choices: Vec<_> = std::iter::once("Расширения")
            .chain(extensions.iter().map(String::as_str))
            .collect();
        combo_preserving(self.controls[&EXTENSIONS], &choices, &previous_extension);
        let extension = self.selected_format(EXTENSIONS);
        self.visible = queue::visible(
            &self.files,
            &text(self.controls[&SEARCH]),
            selected(self.controls[&CATEGORY]),
        );
        if extension != "Расширения" {
            self.visible.retain(|&index| {
                self.files[index]
                    .extension()
                    .is_some_and(|value| value.eq_ignore_ascii_case(&extension))
            });
        }
        send(self.queue, LB_RESETCONTENT, 0, 0);
        for (row, &index) in self.visible.iter().enumerate() {
            let file = &self.files[index];
            let path = wide(file);
            send(self.queue, LB_ADDSTRING, 0, path.as_ptr() as LPARAM);
            if self.marked.contains(file) {
                send(self.queue, LB_SETSEL, 1, row as LPARAM);
            }
        }
        self.update_count();
        self.refresh_formats();
        self.preview_dirty.set(true);
        self.refresh_grid(false);
        if !self.pages.active() {
            let (table, empty) = if self.visible.is_empty() {
                (SW_HIDE, SW_SHOW)
            } else {
                (SW_SHOW, SW_HIDE)
            };
            unsafe {
                ShowWindow(self.queue, table);
                ShowWindow(self.queue_header, table);
                ShowWindow(self.empty_queue, empty);
                InvalidateRect(self.empty_queue, null(), 0);
            }
        }
        self.update_buttons();
    }

    fn selection(&self) -> Vec<usize> {
        self.visible
            .iter()
            .enumerate()
            .filter_map(|(row, &index)| (send(self.queue, LB_GETSEL, row, 0) > 0).then_some(index))
            .collect()
    }

    fn active_files(&self) -> Vec<PathBuf> {
        queue::active(&self.files, &self.visible, &self.marked)
    }

    fn has_page_grid(&self) -> bool {
        self.operation() == 2 && self.mode() == 0
    }

    fn can_execute(&self) -> bool {
        if self.operation() != 2 {
            return !self.visible.is_empty();
        }
        let files = self.active_files();
        if self.has_page_grid() {
            self.grid.can_merge(files.len())
                && files
                    .iter()
                    .all(|file| matches!(formats::for_path(file), Some("PDF" | "DOCX")))
        } else {
            files.len() >= 2
                && files
                    .iter()
                    .all(|file| formats::for_path(file) == Some("DOCX"))
        }
    }

    fn refresh_grid(&mut self, force: bool) {
        let show = self.has_page_grid();
        if !self.pages.active() {
            self.grid.show(show);
            for id in GRID_BUTTONS {
                unsafe { ShowWindow(self.controls[&id], if show { SW_SHOW } else { SW_HIDE }) };
            }
        }
        let files = if show {
            let files = self.active_files();
            if files
                .iter()
                .all(|file| matches!(formats::for_path(file), Some("PDF" | "DOCX")))
            {
                files
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        if let Err(error) = self.grid.load(files, force) {
            self.append(&error.to_string());
        }
    }

    fn poll_grid(&mut self) {
        let loading = self.grid.loading();
        if let Err(error) = self.grid.poll() {
            self.append(&error.to_string());
        }
        if loading && !self.grid.loading() {
            self.update_buttons();
        }
    }
    fn sync_selection(&mut self) {
        for (row, &index) in self.visible.iter().enumerate() {
            let file = &self.files[index];
            if send(self.queue, LB_GETSEL, row, 0) > 0 {
                self.marked.insert(file.clone());
            } else {
                self.marked.remove(file);
            }
        }
        self.update_count();
        self.refresh_formats();
        self.preview_dirty.set(true);
        self.refresh_grid(false);
        self.update_buttons();
        unsafe { InvalidateRect(self.queue_header, null(), 0) };
    }

    fn update_rename_preview(&mut self) {
        if !self.preview_dirty.replace(false) {
            return;
        }
        self.proposed_names.clear();
        if self.operation() == 0
            && !self.visible.is_empty()
            && let Ok(rule) = self.rule(&self.parameters.map(text))
            && let Ok(plan) = jobs::plan(&self.active_files(), &rule)
        {
            self.proposed_names
                .extend(plan.into_iter().filter_map(|entry| {
                    let name = entry
                        .destination()
                        .file_name()?
                        .to_string_lossy()
                        .into_owned();
                    Some((entry.source().to_owned(), name))
                }));
        }
        unsafe { InvalidateRect(self.queue, null(), 0) };
    }

    fn update_count(&self) {
        set_text(
            self.count,
            &format!(
                "Видно {} из {} · выбрано {}",
                self.visible.len(),
                self.files.len(),
                self.marked.len()
            ),
        );
    }

    fn conversion_family(&self) -> Option<Family> {
        match self.mode() {
            1 => Some(Family::Document),
            2 => Some(Family::Presentation),
            3 => Some(Family::Spreadsheet),
            4 => Some(Family::Image),
            _ => None,
        }
    }

    fn selected_format(&self, id: u16) -> String {
        let control = self.controls[&id];
        combo_label(control, selected(control) as u32)
    }

    fn refresh_formats(&self) {
        if self.operation() != 1 {
            return;
        }
        let previous_source = self.selected_format(SOURCE_FORMAT);
        let previous_target = self.selected_format(TARGET_FORMAT);
        let available = self.active_files();
        let (sources, _) = queue::conversion_formats(&available, self.conversion_family(), None);
        let sources: Vec<_> = std::iter::once(AUTO_SOURCE).chain(sources).collect();
        let source = if sources.contains(&previous_source.as_str()) {
            previous_source.as_str()
        } else {
            AUTO_SOURCE
        };
        combo_preserving(self.controls[&SOURCE_FORMAT], &sources, source);
        let (_, targets) = queue::conversion_formats(
            &available,
            self.conversion_family(),
            (source != AUTO_SOURCE).then_some(source),
        );
        combo_preserving(
            self.controls[&TARGET_FORMAT],
            &targets,
            if previous_target.is_empty() {
                "PDF"
            } else {
                &previous_target
            },
        );
    }

    fn append(&self, message: &str) {
        let line = wide(format!("{}\r\n", message.replace('\0', "�")));
        let length = unsafe { GetWindowTextLengthW(self.log) };
        if length > 500_000 {
            send(self.log, EM_SETSEL, 0, 100_000);
            send(self.log, EM_REPLACESEL, 0, wide("").as_ptr() as LPARAM);
        }
        send(self.log, EM_SETSEL, usize::MAX, 0);
        let end = unsafe { GetWindowTextLengthW(self.log) };
        send(self.log, EM_SETSEL, end as usize, end as LPARAM);
        send(self.log, EM_REPLACESEL, 0, line.as_ptr() as LPARAM);
        send(self.log, EM_SCROLLCARET, 0, 0);
        self.profile.log(message);
    }

    fn rule(&self, values: &[String; 3]) -> io::Result<Rule> {
        let [first, second, _] = values;
        Ok(match self.mode() {
            0 => Rule::Template(Template::parse(first)?),
            1 | 2 => Rule::Add {
                text: first.clone(),
                end: self.mode() == 2,
            },
            3 | 4 => Rule::RemoveCharacters {
                count: number(first)?,
                end: self.mode() == 4,
            },
            5 | 6 => Rule::Replace {
                find: first.clone(),
                replacement: if self.mode() == 6 {
                    second.clone()
                } else {
                    String::new()
                },
            },
            7 => Rule::Case(match first.trim() {
                "lower" => Case::Lower,
                "upper" => Case::Upper,
                "title" => Case::Title,
                "sentence" => Case::Sentence,
                "swap" => Case::Swap,
                _ => {
                    return Err(io::Error::other(
                        "Выберите lower, upper, title, sentence или swap",
                    ));
                }
            }),
            8 => {
                let [start, step, digits] = self.number_fields.map(text);
                let (start, step, digits) = (number(&start)?, number(&step)?, number(&digits)?);
                match self.numbering {
                    NumberingMode::Date => Rule::DatedSequence {
                        start,
                        step,
                        digits,
                        day_first: second.trim() == "dmy",
                    },
                    NumberingMode::Prefix => Rule::Sequence {
                        start,
                        step,
                        digits,
                        prefix: second.clone(),
                        separator: String::new(),
                        keep_name: false,
                    },
                    NumberingMode::Simple => Rule::Sequence {
                        start,
                        step,
                        digits,
                        prefix: self.plain_prefix.clone(),
                        separator: second.clone(),
                        keep_name: true,
                    },
                }
            }
            _ => Rule::Date {
                day_first: first.trim() == "dmy",
            },
        })
    }

    fn prepare(&self, preview: bool) -> io::Result<Option<Job>> {
        let files = self.active_files();
        if files.is_empty() {
            return Err(io::Error::other(if self.files.is_empty() {
                "Добавьте файлы в очередь"
            } else {
                "В текущем фильтре нет файлов для операции"
            }));
        }
        let values = self.parameters.map(text);
        let [first, second, third] = &values;
        let job = match self.operation() {
            0 => {
                let entries = jobs::plan(&files, &self.rule(&values)?)?;
                let mut summary = format!("Файлов в плане: {}\n", entries.len());
                for entry in entries.iter().take(15) {
                    let name = |path: &Path| {
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    };
                    summary.push_str(&format!(
                        "{} → {}\n",
                        name(entry.source()),
                        name(entry.destination())
                    ));
                }
                if entries.len() > 15 {
                    summary.push_str("…\n");
                }
                if preview {
                    for entry in &entries {
                        self.append(&format!(
                            "{} → {}",
                            entry.source().display(),
                            entry.destination().display()
                        ));
                    }
                    message(self.window, &summary, MB_OK | MB_ICONINFORMATION);
                    return Ok(None);
                }
                if !self.confirm(&format!("{summary}\nПереименовать файлы в их папках?"))
                {
                    return Ok(None);
                }
                Job::Rename(entries)
            }
            1 => {
                let target = self.selected_format(TARGET_FORMAT);
                let family = self.conversion_family();
                let source = self.selected_format(SOURCE_FORMAT);
                let source = (!source.is_empty() && source != AUTO_SOURCE).then_some(source);
                let files: Vec<_> = files
                    .into_iter()
                    .filter(|path| {
                        formats::for_path(path).is_some_and(|format| {
                            source.as_deref().is_none_or(|value| value == format)
                                && formats::route(format, &target, family).is_some()
                        })
                    })
                    .collect();
                if files.is_empty() {
                    return Err(io::Error::other(
                        "В очереди нет файлов для выбранного маршрута",
                    ));
                }
                if target == "DOCX"
                    && files
                        .iter()
                        .any(|path| formats::for_path(path) == Some("PDF"))
                    && !self.confirm(
                        "При конвертации PDF в DOCX часть оформления может измениться. Продолжить?",
                    )
                {
                    return Ok(None);
                }
                Job::Convert {
                    files: files
                        .into_iter()
                        .map(|file| (file, Default::default()))
                        .collect(),
                    source,
                    target,
                    family,
                    folder: folder(third, true),
                    sample: preview,
                }
            }
            2 => {
                let (format, extension) = if self.mode() == 0 {
                    (MergeFormat::Pdf, "pdf")
                } else {
                    (MergeFormat::Docx, "docx")
                };
                if self.has_page_grid() && self.grid.loading() {
                    return Err(io::Error::other("Дождитесь загрузки страниц"));
                }
                if files.iter().any(|file| match format {
                    MergeFormat::Pdf => !matches!(formats::for_path(file), Some("PDF" | "DOCX")),
                    MergeFormat::Docx => formats::for_path(file) != Some("DOCX"),
                }) {
                    return Err(io::Error::other(
                        "Для выбранного формата результата в очереди есть неподходящие файлы",
                    ));
                }
                let (pages, revisions) = if self.has_page_grid() {
                    self.grid.plan(&files)?
                } else {
                    (Vec::new(), None)
                };
                if (pages.is_empty() && files.len() < 2) || (!pages.is_empty() && pages.len() < 2) {
                    return Err(io::Error::other(
                        "Для объединения нужны два документа или две страницы",
                    ));
                }
                let target = native::dialog(self.window, Some(extension))?
                    .into_iter()
                    .next();
                let Some(target) = target else {
                    return Ok(None);
                };
                if !self.confirm(&format!("Создать «{}»?", target.display())) {
                    return Ok(None);
                }
                Job::Merge {
                    files,
                    target,
                    format,
                    pages,
                    revisions,
                }
            }
            _ => {
                let mode = self.mode();
                let method = match mode {
                    1 => PdfMethod::Maximum,
                    2 => PdfMethod::Quality,
                    3 => PdfMethod::Optimize,
                    _ => PdfMethod::Auto,
                };
                let quality = if mode == 4 { number(first)? } else { 65 };
                let replace = second.trim().to_lowercase() == "заменить";
                let files: Vec<_> = files
                    .into_iter()
                    .filter(|path| {
                        let format = formats::for_path(path);
                        if mode == 4 {
                            matches!(format, Some("JPG" | "JPEG" | "WEBP" | "PNG" | "TIFF"))
                        } else {
                            format == Some("PDF")
                        }
                    })
                    .collect();
                if files.is_empty() {
                    return Err(io::Error::other(
                        "В очереди нет файлов для выбранного вида сжатия",
                    ));
                }
                if replace && !self.confirm("Заменить оригиналы файлами меньшего размера?")
                {
                    return Ok(None);
                }
                Job::Compress {
                    files,
                    folder: folder(second, false),
                    quality,
                    method,
                    replace,
                }
            }
        };
        Ok(Some(job))
    }

    fn confirm(&self, body: &str) -> bool {
        message(
            self.window,
            body,
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }

    fn command(&mut self, id: u16, event: u16) -> io::Result<()> {
        if pages::handles(id) {
            self.open_page(id);
            return Ok(());
        }
        if self.pages.active() && (OPERATION_TABS.contains(&id) || id == FOCUS_SEARCH) {
            self.close_page();
        }
        if self.active.is_some() && !matches!(id, CANCEL | OPEN | OPEN_FOLDER | DETAILS) {
            pages::action(self, id)?;
            return Ok(());
        }
        match id {
            ADD => self.add(native::dialog(self.window, None)?),
            ADD_FOLDER => {
                if let Some(folder) = native::folder_dialog(self.window)? {
                    self.add(vec![folder]);
                }
            }
            QUEUE_ACTIONS => self.popup(QUEUE_ACTIONS, &self.queue_menu),
            DETAILS => {
                self.show_details = !self.show_details;
                unsafe { ShowWindow(self.log, if self.show_details { SW_SHOW } else { SW_HIDE }) };
                self.layout();
            }
            SELECT_HEADER => {
                let all_marked = self
                    .visible
                    .iter()
                    .all(|&index| self.marked.contains(&self.files[index]));
                send(self.queue, LB_SETSEL, usize::from(!all_marked), -1);
                self.sync_selection();
            }
            field if (RULE_FIELD..RULE_FIELD + 3).contains(&field) && event == EN_CHANGE as u16 => {
                if field == RULE_FIELD + 1 && self.is_numbering() {
                    let index = self.numbering_index();
                    self.number_options[index] = text(self.parameters[1]);
                }
                self.preview_dirty.set(true);
            }
            field
                if (NUMBER_EDIT..NUMBER_EDIT + 3).contains(&field) && event == EN_CHANGE as u16 =>
            {
                let index = self.numbering_index();
                let field = (field - NUMBER_EDIT) as usize;
                self.number_values[index][field] = text(self.number_fields[field]);
                self.preview_dirty.set(true);
            }
            target if NUMBERING_TABS.iter().any(|&(id, _, _)| id == target) => {
                if let Some((_, mode, _)) = NUMBERING_TABS.iter().find(|&&(id, _, _)| id == target)
                {
                    self.number_options[self.numbering_index()] = text(self.parameters[1]);
                    self.number_values[self.numbering_index()] = self.number_fields.map(text);
                    self.numbering = *mode;
                    self.preview_dirty.set(true);
                    self.show_numbering();
                }
            }
            target if DATE_FORMATS.iter().any(|&(id, _, _)| id == target) => {
                if let Some((_, _, format)) = DATE_FORMATS.iter().find(|&&(id, _, _)| id == target)
                {
                    self.number_options[2] = (*format).to_owned();
                    self.show_numbering();
                    self.preview_dirty.set(true);
                }
            }
            CLEAR if self.confirm("Очистить очередь?") => {
                self.files.clear();
                self.marked.clear();
                self.refresh_queue();
            }
            REMOVE => {
                for index in self.selection().into_iter().rev() {
                    self.marked.remove(&self.files.remove(index));
                }
                self.refresh_queue();
            }
            UP | DOWN => {
                if let [index] = self.selection().as_slice()
                    && let Some(row) = self.visible.iter().position(|value| value == index)
                {
                    let other = if id == UP {
                        row.checked_sub(1)
                    } else {
                        row.checked_add(1)
                    };
                    if let Some(other) = other.and_then(|row| self.visible.get(row)) {
                        self.files.swap(*index, *other);
                        self.refresh_queue();
                    }
                }
            }
            tab if OPERATION_TABS.contains(&tab) => {
                if let Some(index) = OPERATION_TABS.iter().position(|&id| id == tab)
                    && index != self.operation
                {
                    self.operation = index;
                    self.operation_changed();
                }
            }
            MODE if event == CBN_SELCHANGE as u16 => {
                self.mode_changed();
                self.refresh_grid(false);
                self.update_buttons();
            }
            SEARCH if event == EN_CHANGE as u16 => self.refresh_queue(),
            FOCUS_SEARCH => unsafe {
                SetFocus(self.controls[&SEARCH]);
            },
            SELECT_VISIBLE => self.select_visible(),
            CATEGORY | EXTENSIONS if event == CBN_SELCHANGE as u16 => self.refresh_queue(),
            SOURCE_FORMAT if event == CBN_SELCHANGE as u16 => self.refresh_formats(),
            FILE_QUEUE if event == LBN_SELCHANGE as u16 => self.sync_selection(),
            TEMPLATES if event == CBN_SELCHANGE as u16 => {
                if let Some(index) = selected(self.controls[&TEMPLATES]).checked_sub(1)
                    && let Some(preset) = self.profile.template_at(index)
                {
                    send(self.controls[&MODE], CB_SETCURSEL, preset.mode, 0);
                    self.mode_changed();
                    if let Some(mode) = preset.numbering {
                        self.numbering = mode;
                        let option = if mode == NumberingMode::Simple {
                            &preset.values[2]
                        } else {
                            &preset.values[1]
                        };
                        self.number_options[self.numbering_index()] = option.clone();
                        if mode == NumberingMode::Simple {
                            self.plain_prefix = preset.values[1].clone();
                        }
                        let index = self.numbering_index();
                        for (field, value) in self.number_values[index]
                            .iter_mut()
                            .zip(preset.values[0].split(','))
                        {
                            *field = value.to_owned();
                        }
                        self.show_numbering();
                        self.preview_dirty.set(true);
                    } else {
                        for (field, value) in self.parameters.into_iter().zip(&preset.values) {
                            set_text(field, value);
                        }
                        self.preview_dirty.set(true);
                    }
                }
            }
            SAVE_TEMPLATE => self.save_template()?,
            RENAME_TEMPLATE | REMOVE_TEMPLATE => self.manage_template(id)?,
            IMPORT_TEMPLATES | EXPORT_TEMPLATES => {
                let save = id == EXPORT_TEMPLATES;
                if let Some(path) = native::template_dialog(self.window, save)? {
                    if save {
                        self.profile.export_templates(&path)?;
                        self.append(&format!("Шаблоны сохранены — {}", path.display()));
                    } else {
                        let count = self.profile.import_templates(&path)?;
                        self.refresh_templates();
                        self.append(&format!("Импортировано шаблонов: {count}"));
                    }
                }
            }
            PREVIEW if self.has_page_grid() => {
                self.refresh_grid(true);
                self.update_buttons();
            }
            PREVIOUS_PAGE | NEXT_PAGE => self.grid.move_focused(id == NEXT_PAGE)?,
            SELECT_PAGES => {
                self.grid.select_all();
                self.update_buttons();
            }
            EXECUTE | PREVIEW => {
                if let Some(job) = self.prepare(id == PREVIEW)? {
                    if self.operation() == 1 {
                        self.profile.remember_conversion(&text(self.parameters[2]));
                    }
                    if self.operation() == 3 && self.mode() == 4 {
                        self.profile.remember_compression(&text(self.parameters[1]));
                    }
                    self.start_operation(job)?;
                    self.retry = None;
                }
            }
            ENGINES => {
                if self.confirm("Проверить и установить недостающие движки ArtCraft?")
                {
                    self.active = Some(jobs::start(Job::Engines)?);
                    self.update_buttons();
                }
            }
            CHECK_UPDATE => {
                self.active = Some(jobs::start(Job::CheckUpdate { quiet: false })?);
                self.update_buttons();
            }
            AUTO_UPDATE_CHECK => {
                let previous = self.profile.flag("auto_check_updates");
                self.profile.remember_flag("auto_check_updates", !previous);
                if let Err(error) = self.profile.save() {
                    self.profile.remember_flag("auto_check_updates", previous);
                    return Err(error);
                }
                self.layout();
            }
            THEME_SYSTEM | THEME_LIGHT | THEME_DARK => {
                let mode = match id {
                    THEME_LIGHT => appearance::Mode::Light,
                    THEME_DARK => appearance::Mode::Dark,
                    _ => appearance::Mode::System,
                };
                let previous = self.style.mode;
                self.change_style(mode, self.style.dpi)?;
                if let Err(error) = self.profile.set_theme(mode) {
                    let _ = self.change_style(previous, self.style.dpi);
                    return Err(error);
                }
            }
            CANCEL => {
                if self.active.is_some() {
                    self.cancel();
                } else if self.grid.loading() {
                    self.grid.cancel();
                    self.update_buttons();
                }
            }
            RETRY => {
                let confirmed = match self.retry.as_deref() {
                    Some(Job::Rename(_)) => self
                        .confirm("Повторить переименование оставшихся файлов по прежнему плану?"),
                    Some(Job::Compress { replace: true, .. }) => {
                        self.confirm("Повторить сжатие оставшихся файлов с заменой оригиналов?")
                    }
                    Some(_) => true,
                    None => false,
                };
                if confirmed && let Some(job) = self.retry.take() {
                    self.start_operation(*job)?;
                }
            }
            AUTO_CLEAR => {
                self.profile.toggle_auto_clear(None)?;
                self.layout();
            }
            key if CLEAR_BY_OPERATION.iter().any(|&(id, _, _)| id == key) => {
                if let Some((_, operation, _)) =
                    CLEAR_BY_OPERATION.iter().find(|&&(id, _, _)| id == key)
                {
                    self.profile.toggle_auto_clear(Some(operation))?;
                    self.layout();
                }
            }
            REGISTER_MENU | UNREGISTER_MENU => {
                let register = id == REGISTER_MENU;
                let prompt = if register {
                    "Добавить команду «Добавить в Мультифору» в Проводник?"
                } else {
                    "Удалить команду «Добавить в Мультифору» из Проводника?"
                };
                if self.confirm(prompt) {
                    shell::context_menu(register)?;
                    self.profile.remember_flag("windows_context_menu", register);
                    self.append("Меню Проводника обновлено");
                }
            }
            DESKTOP_SHORTCUT | START_SHORTCUT => {
                let desktop = id == DESKTOP_SHORTCUT;
                shell::shortcut(desktop)?;
                self.profile.remember_flag(
                    if desktop {
                        "desktop_shortcut"
                    } else {
                        "start_menu_shortcut"
                    },
                    true,
                );
                self.append("Ярлык создан");
            }
            OPEN => {
                if let Some(path) = &self.output {
                    native::open(self.window, path)?;
                }
            }
            OPEN_FOLDER => {
                if let Some(folder) = self.output.as_deref().and_then(Path::parent) {
                    native::open(self.window, folder)?;
                }
            }
            _ => pages::action(self, id)?,
        }
        Ok(())
    }

    fn cancel(&self) {
        if let Some(active) = &self.active {
            active.cancelled.store(true, Ordering::Relaxed);
        }
    }

    fn start_operation(&mut self, job: Job) -> io::Result<()> {
        let clear_scope = job
            .auto_clear_key()
            .filter(|key| {
                self.profile.auto_clear_master() && self.profile.auto_clear_operation(key)
            })
            .map(|_| self.files.iter().cloned().collect());
        self.active = Some(jobs::start(job)?);
        self.clear_scope = clear_scope;
        self.update_buttons();
        Ok(())
    }

    fn popup(&self, control: u16, menu: &Menu) {
        let mut area = RECT::default();
        if unsafe { GetWindowRect(self.controls[&control], &mut area) } != 0 {
            let command = unsafe {
                TrackPopupMenu(
                    menu.0,
                    TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
                    area.left,
                    area.bottom,
                    0,
                    self.window,
                    null(),
                )
            };
            if command != 0 {
                unsafe { PostMessageW(self.window, WM_COMMAND, command as WPARAM, 0) };
            }
        }
    }

    fn handle_update(&mut self, update: UpdateAction) -> io::Result<()> {
        match update {
            UpdateAction::Available(release) => {
                if release.can_install(&std::env::current_exe()?) {
                    if self.confirm(&format!(
                        "Доступна Мультифора {}. Скачать и запустить установщик?",
                        release.tag()
                    )) {
                        self.active = Some(jobs::start(Job::DownloadUpdate(release))?);
                        self.update_buttons();
                    }
                } else if self.confirm(&format!(
                    "Доступна Мультифора {}. Открыть страницу выпуска?",
                    release.tag()
                )) {
                    native::open(self.window, Path::new(&release.page()))?;
                }
            }
            UpdateAction::Installer(installer) => {
                self.save_profile();
                native::open(self.window, installer.path())?;
                installer.keep();
                unsafe { PostMessageW(self.window, WM_CLOSE, 0, 0) };
            }
        }
        Ok(())
    }

    fn receive(&mut self) {
        let mut queue_changed = false;
        while let Some(active) = &self.active {
            let event = match active.receiver.try_recv() {
                Ok(event) => event,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Event::Done,
            };
            match event {
                Event::Log(line) => self.append(&line),
                Event::Output {
                    output,
                    add_to_queue,
                } => {
                    self.append(&format!("Готово — {}", output.path.display()));
                    for warning in output.warnings {
                        self.append(&warning);
                    }
                    if add_to_queue {
                        let before = self.files.len();
                        self.add_file(output.path.clone());
                        if self.files.len() != before {
                            queue_changed = true;
                            if let Some(scope) = &mut self.clear_scope {
                                scope.insert(output.path.clone());
                            }
                        }
                    }
                    self.output = Some(output.path);
                    unsafe {
                        EnableWindow(self.controls[&OPEN], 1);
                        EnableWindow(self.controls[&OPEN_FOLDER], 1);
                    }
                }
                Event::Renamed(paths) => {
                    let marked = self.marked.clone();
                    for (source, _) in &paths {
                        self.marked.remove(source);
                    }
                    for (source, actual) in &paths {
                        if marked.contains(source) {
                            self.marked.insert(actual.clone());
                        }
                    }
                    for file in &mut self.files {
                        if let Some((_, actual)) = paths.iter().find(|(source, _)| source == file) {
                            *file = actual.clone();
                        }
                    }
                    if let Some(scope) = &mut self.clear_scope {
                        let relocated: Vec<_> = paths
                            .iter()
                            .filter_map(|(source, actual)| {
                                scope.remove(source).then_some(actual.clone())
                            })
                            .collect();
                        scope.extend(relocated);
                    }
                    queue_changed = true;
                    if let Some((_, path)) = paths.last() {
                        self.output = Some(path.clone());
                        unsafe {
                            EnableWindow(self.controls[&OPEN], 1);
                            EnableWindow(self.controls[&OPEN_FOLDER], 1);
                        }
                    }
                }
                Event::Retry(job) => self.retry = Some(job),
                Event::Update(release) => self.update = Some(UpdateAction::Available(release)),
                Event::Installer(installer) => {
                    self.update = Some(UpdateAction::Installer(installer))
                }
                Event::Succeeded => {
                    if let Some(scope) = self.clear_scope.take() {
                        self.files.retain(|file| !scope.contains(file));
                        self.marked.retain(|file| !scope.contains(file));
                        queue_changed = true;
                        self.append("Список очищен. Файлы на диске сохранены.");
                    }
                }
                Event::Done => {
                    self.active = None;
                    self.clear_scope = None;
                    self.update_buttons();
                    if self.closing {
                        self.update = None;
                        unsafe { PostMessageW(self.window, WM_CLOSE, 0, 0) };
                    } else if let Some(update) = self.update.take()
                        && let Err(error) = self.handle_update(update)
                    {
                        message(self.window, &error.to_string(), MB_OK | MB_ICONERROR);
                    }
                }
            }
        }
        if queue_changed {
            self.refresh_queue();
        }
    }

    fn save_profile(&mut self) {
        self.profile.remember_operation(self.operation());
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(self.window, &mut placement) } != 0 {
            self.profile.remember_window(
                placement.rcNormalPosition,
                placement.showCmd == SW_SHOWMAXIMIZED as u32,
            );
        }
        if let Err(error) = self.profile.save() {
            self.append(&format!("Не удалось сохранить настройки: {error}"));
        }
    }
}

fn menu_items(commands: &[(u16, &str)]) -> io::Result<Menu> {
    let popup = unsafe { CreatePopupMenu() };
    if popup.is_null() {
        return Err(io::Error::last_os_error());
    }
    for &(id, label) in commands {
        if unsafe { AppendMenuW(popup, MF_STRING, id as usize, wide(label).as_ptr()) } == 0 {
            let error = io::Error::last_os_error();
            unsafe {
                DestroyMenu(popup);
            }
            return Err(error);
        }
    }
    Ok(Menu(popup))
}

fn append_menu(menu: HMENU, name: &str, commands: &[(u16, &str)]) -> io::Result<()> {
    let popup = menu_items(commands)?;
    if unsafe { AppendMenuW(menu, MF_POPUP, popup.0 as usize, wide(name).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // Уничтожение родительского меню освобождает прикреплённое подменю.
    std::mem::forget(popup);
    Ok(())
}

fn selected(control: HWND) -> usize {
    send(control, CB_GETCURSEL, 0, 0).max(0) as usize
}

fn combo(control: HWND, choices: &[&str]) {
    send(control, CB_RESETCONTENT, 0, 0);
    for choice in choices {
        send(control, CB_ADDSTRING, 0, wide(choice).as_ptr() as LPARAM);
    }
    send(control, CB_SETCURSEL, 0, 0);
}

fn combo_preserving(control: HWND, choices: &[&str], preferred: &str) {
    combo(control, choices);
    if let Some(index) = choices.iter().position(|&choice| choice == preferred) {
        send(control, CB_SETCURSEL, index, 0);
    }
}

fn combo_label(control: HWND, row: u32) -> String {
    let length = send(control, CB_GETLBTEXTLEN, row as WPARAM, 0);
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = send(
        control,
        CB_GETLBTEXT,
        row as WPARAM,
        buffer.as_mut_ptr() as LPARAM,
    );
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn number<T: std::str::FromStr>(input: &str) -> io::Result<T> {
    input
        .trim()
        .parse()
        .map_err(|_| io::Error::other(format!("Некорректное число «{input}»")))
}

fn folder(value: &str, conversion: bool) -> Folder {
    match value.trim() {
        "" | "рядом" | "заменить" => Folder::Beside,
        "подпапка" if conversion => Folder::Converted,
        value => Folder::Custom(PathBuf::from(value)),
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    id: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if id == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    let pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const WindowState;
    let state = unsafe { pointer.as_ref() };
    if id == WM_COPYDATA {
        return match (state, unsafe { instance::decode(lparam) }) {
            (Some(state), Some(mut paths)) => {
                let mut incoming = state.incoming.borrow_mut();
                if incoming.len() + paths.len() > 8192 {
                    return 0;
                }
                incoming.append(&mut paths);
                1
            }
            _ => 0,
        };
    }
    if let Some(state) = state
        && let Ok(mut app) = state.app.try_borrow_mut()
    {
        match id {
            WM_ERASEBKGND | WM_PRINTCLIENT => {
                app.paint_background(wparam as HDC);
                return 1;
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = unsafe { BeginPaint(window, &mut paint) };
                if !dc.is_null() {
                    app.paint_background(dc);
                }
                unsafe { EndPaint(window, &paint) };
                return 0;
            }
            native::PAINT_COMBO => {
                let combo = lparam as HWND;
                let mut area = RECT::default();
                unsafe { GetClientRect(combo, &mut area) };
                let label = combo_label(combo, selected(combo) as u32);
                app.style.combo(
                    wparam as HDC,
                    &area,
                    &label,
                    unsafe { GetFocus() } == combo,
                    unsafe { IsWindowEnabled(combo) } != 0,
                );
                return 1;
            }
            native::PRINT_EDIT => {
                let edit = lparam as HWND;
                let mut area = RECT::default();
                unsafe { GetClientRect(edit, &mut area) };
                let label = text(edit);
                let cue = label.is_empty() && edit == app.controls[&SEARCH];
                app.style.print_edit(
                    wparam as HDC,
                    &area,
                    if cue {
                        "Поиск по имени файла"
                    } else {
                        &label
                    },
                    cue,
                );
                return 1;
            }
            WM_DRAWITEM => {
                if let Some(item) = unsafe { (lparam as *const DRAWITEMSTRUCT).as_ref() } {
                    app.draw(item);
                    return 1;
                }
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let control = lparam as HWND;
                if app.labels.contains(&control)
                    || app.number_labels.contains(&control)
                    || control == app.rule_label
                {
                    return app.style.card_label(wparam as HDC);
                }
                let field = id != WM_CTLCOLORSTATIC || control == app.log;
                return app
                    .style
                    .control_color(wparam as HDC, field, control == app.count);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                let (mode, dpi) = (app.style.mode, app.style.dpi);
                if let Err(error) = app.change_style(mode, dpi) {
                    app.append(&error.to_string());
                }
            }
            WM_GETMINMAXINFO => {
                if let Some(bounds) = unsafe { (lparam as *mut MINMAXINFO).as_mut() } {
                    bounds.ptMinTrackSize.x = app.style.px(MIN_WIDTH);
                    bounds.ptMinTrackSize.y = app.style.px(MIN_HEIGHT);
                    return 0;
                }
            }
            WM_DPICHANGED => {
                let dpi = (wparam as u16).max(1) as u32;
                let mode = app.style.mode;
                if let Err(error) = app.change_style(mode, dpi) {
                    app.append(&error.to_string());
                }
                if let Some(rect) = unsafe { (lparam as *const RECT).as_ref() } {
                    unsafe {
                        SetWindowPos(
                            window,
                            null_mut(),
                            rect.left,
                            rect.top,
                            rect.right - rect.left,
                            rect.bottom - rect.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        )
                    };
                }
                app.layout();
                return 0;
            }
            WM_SIZE => {
                app.layout();
                return 0;
            }
            WM_COMMAND => {
                if let Err(error) = app.command(wparam as u16, (wparam >> 16) as u16) {
                    message(window, &error.to_string(), MB_OK | MB_ICONERROR);
                }
                return 0;
            }
            WM_NOTIFY => {
                if let Some(header) = unsafe { (lparam as *const NMHDR).as_ref() }
                    && header.hwndFrom == app.grid.window
                {
                    if header.code == NM_CUSTOMDRAW {
                        let event = unsafe { &*(lparam as *const NMCUSTOMDRAW) };
                        return app.grid.draw(&app.style, event);
                    } else if header.code == LVN_ITEMCHANGED {
                        app.grid.update_caption();
                        unsafe {
                            EnableWindow(
                                app.controls[&EXECUTE],
                                i32::from(app.active.is_none() && app.can_execute()),
                            );
                        }
                    } else if header.code == LVN_BEGINDRAG && app.active.is_none() {
                        let event = unsafe { &*(lparam as *const NMLISTVIEW) };
                        if app.grid.start_drag(event.iItem) {
                            unsafe { SetCapture(window) };
                        }
                    }
                    return 0;
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                let position = if id == WM_LBUTTONUP {
                    let mut point = POINT::default();
                    (unsafe { GetCursorPos(&mut point) } != 0
                        && unsafe { ScreenToClient(app.grid.window, &mut point) } != 0)
                        .then_some(point)
                } else {
                    None
                };
                let result = app.grid.end_drag(position);
                if id == WM_LBUTTONUP && unsafe { GetCapture() } == window {
                    unsafe { ReleaseCapture() };
                }
                if !matches!(result, Ok(false)) {
                    if let Err(error) = result {
                        app.append(&error.to_string());
                    }
                    return 0;
                }
            }
            WM_DROPFILES => {
                app.add(native::drop_paths(wparam as HDROP));
                return 0;
            }
            WM_TIMER => {
                let App {
                    style,
                    buttons,
                    pages,
                    ..
                } = &mut *app;
                style.refresh_hover(buttons.iter().copied().chain(pages.buttons()));
                app.receive();
                app.poll_grid();
                app.update_rename_preview();
                let paths = std::mem::take(&mut *state.incoming.borrow_mut());
                if !paths.is_empty() {
                    app.add(paths);
                }
                return 0;
            }
            WM_CLOSE => {
                if app.active.is_some() {
                    if app.confirm("Отменить операцию и закрыть окно?")
                    {
                        app.closing = true;
                        app.cancel();
                    }
                    return 0;
                }
                app.save_profile();
                app.grid.clear();
            }
            _ => {}
        }
    } else if id == WM_DROPFILES {
        native::drop_paths(wparam as HDROP);
        return 0;
    }
    unsafe { DefWindowProcW(window, id, wparam, lparam) }
}

pub(super) fn startup_error(error: &io::Error) {
    message(null_mut(), &error.to_string(), MB_OK | MB_ICONERROR);
}

pub(super) fn run(paths: Vec<PathBuf>, smoke: bool) -> io::Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let _guard = if smoke {
        None
    } else {
        let Some(guard) = instance::guard(&paths)? else {
            return Ok(());
        };
        Some(guard)
    };
    let class = instance::class();
    let instance = unsafe { GetModuleHandleW(null()) };
    let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
    let icon = native::Icon::load();
    let descriptor = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hIcon: icon
            .as_ref()
            .map(native::Icon::handle)
            .unwrap_or_else(|| unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }),
        hbrBackground: null_mut(),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&descriptor) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Мультифора").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            920 * dpi / 96,
            660 * dpi / 96,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut app = match App::new(window) {
        Ok(app) => app,
        Err(error) => {
            unsafe { DestroyWindow(window) };
            return Err(error);
        }
    };
    app.add(paths);
    app.layout();
    if smoke {
        let result = check_window(&mut app);
        #[cfg(test)]
        let result = result.and_then(|()| layout_tests::check_painted_window(app));
        unsafe { DestroyWindow(window) };
        return result;
    }
    let placement = app.profile.window();
    if app.profile.flag("auto_check_updates") {
        match jobs::start(Job::CheckUpdate { quiet: true }) {
            Ok(active) => {
                app.active = Some(active);
                app.update_buttons();
            }
            Err(error) => app.append(&error.to_string()),
        }
    }
    let state = Box::new(WindowState {
        app: RefCell::new(app),
        incoming: RefCell::new(Vec::new()),
    });
    unsafe {
        SetWindowLongPtrW(
            window,
            GWLP_USERDATA,
            &*state as *const WindowState as isize,
        );
        DragAcceptFiles(window, 1);
        SetTimer(window, 1, 75, None);
        if let Some((x, y, width, height, maximized)) = placement {
            let (min_width, min_height) = {
                let app = state.app.borrow();
                (app.style.px(MIN_WIDTH), app.style.px(MIN_HEIGHT))
            };
            MoveWindow(
                window,
                x,
                y,
                width.max(min_width),
                height.max(min_height),
                1,
            );
            ShowWindow(window, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOW });
        } else {
            ShowWindow(window, SW_SHOW);
        }
        let mut msg = MSG::default();
        loop {
            let result = GetMessageW(&mut msg, null_mut(), 0, 0);
            if result == -1 {
                DestroyWindow(window);
                return Err(io::Error::last_os_error());
            }
            if result == 0 {
                break;
            }
            if msg.message == WM_KEYDOWN {
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                let focus = GetFocus();
                let app = state.app.borrow();
                let key = msg.wParam as u16;
                let command = (focus == app.grid.window)
                    .then(|| grid_command(key, ctrl))
                    .flatten()
                    .or_else(|| keyboard_command(key, ctrl, focus == app.queue));
                drop(app);
                if let Some(command) = command {
                    PostMessageW(window, WM_COMMAND, command as WPARAM, 0);
                    continue;
                }
            }
            if IsDialogMessageW(window, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod layout_tests;

fn grid_command(key: u16, control: bool) -> Option<u16> {
    match (key, control) {
        (VK_LEFT, true) => Some(PREVIOUS_PAGE),
        (VK_RIGHT, true) => Some(NEXT_PAGE),
        (0x41, true) => Some(SELECT_PAGES),
        _ => None,
    }
}

fn keyboard_command(key: u16, control: bool, queue: bool) -> Option<u16> {
    match (key, control, queue) {
        (VK_F1, false, _) => Some(HELP),
        (VK_F5, false, _) => Some(OPERATION_TABS[0]),
        (VK_F6, false, _) => Some(OPERATION_TABS[1]),
        (VK_F7, false, _) => Some(OPERATION_TABS[3]),
        (VK_F8, false, _) => Some(OPERATION_TABS[2]),
        (VK_ESCAPE, false, _) => Some(CANCEL),
        (VK_DELETE, false, true) => Some(REMOVE),
        (0x0d, false, true) => Some(EXECUTE),
        (0x41, true, true) => Some(SELECT_VISIBLE),
        (0x46, true, _) => Some(FOCUS_SEARCH),
        (0x31, true, _) => Some(OPEN),
        (0x32, true, _) => Some(OPEN_FOLDER),
        _ => None,
    }
}

fn check_window(app: &mut App) -> io::Result<()> {
    use appearance::Mode;

    app.files = vec![PathBuf::from(format!(
        "C:/Проверка/{}/Длинный файл.pdf",
        "Имя".repeat(90)
    ))];
    app.refresh_queue();
    app.select_visible();
    if app.active_files() != app.files
        || keyboard_command(VK_F8, false, true) != Some(OPERATION_TABS[2])
    {
        return Err(io::Error::other(
            "Проверка очереди и клавиатуры не пройдена",
        ));
    }
    app.command(OPERATION_TABS[1], 0)?;
    if combo_label(app.controls[&SOURCE_FORMAT], 1) != "PDF"
        || formats::route("PDF", &app.selected_format(TARGET_FORMAT), None).is_none()
    {
        return Err(io::Error::other(
            "В списках конвертации отсутствуют форматы из маршрута PDF",
        ));
    }
    for (mode, dpi, row_height) in [(Mode::Light, 96, 32), (Mode::Dark, 144, 48)] {
        app.change_style(mode, dpi)?;
        if send(app.queue, LB_GETITEMHEIGHT, 0, 0) != row_height
            || send(app.queue, LB_GETTEXTLEN, 0, 0) <= 260
            || !app.style.has_icons(ICONS.len())
        {
            return Err(io::Error::other(
                "Проверка оформления и масштабирования не пройдена",
            ));
        }
        app.style.check_primary_button(app.controls[&ADD], ADD)?;
    }
    Ok(())
}
