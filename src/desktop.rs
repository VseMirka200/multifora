mod instance;
mod jobs;
mod native;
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
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_BITMAP, SS_CENTERIMAGE};
use windows_sys::Win32::UI::Controls::{EM_REPLACESEL, EM_SCROLLCARET, EM_SETCUEBANNER, EM_SETSEL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ADD: u16 = 101;
const REMOVE: u16 = 102;
const CLEAR: u16 = 103;
const UP: u16 = 104;
const DOWN: u16 = 105;
const OPERATION: u16 = 106;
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
const PREVIOUS_DOCUMENT: u16 = 126;
const NEXT_DOCUMENT: u16 = 127;
const PREVIOUS_PAGE: u16 = 128;
const NEXT_PAGE: u16 = 129;
const ADD_PAGE: u16 = 130;
const CLOSE_PREVIEW: u16 = 131;
const CHECK_UPDATE: u16 = 132;
const AUTO_UPDATE_CHECK: u16 = 133;
const PREVIEW_CONTROLS: [u16; 6] = [
    PREVIOUS_DOCUMENT,
    NEXT_DOCUMENT,
    PREVIOUS_PAGE,
    NEXT_PAGE,
    ADD_PAGE,
    CLOSE_PREVIEW,
];

const RENAME_MODES: &[&str] = &[
    "Маска",
    "Префикс",
    "Суффикс",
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
    queue: HWND,
    log: HWND,
    count: HWND,
    preview_picture: HWND,
    preview_caption: HWND,
    preview: Option<preview::Preview>,
    labels: [HWND; 3],
    parameters: [HWND; 3],
    files: Vec<PathBuf>,
    visible: Vec<usize>,
    marked: BTreeSet<PathBuf>,
    output: Option<PathBuf>,
    active: Option<Active>,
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

impl App {
    fn new(window: HWND) -> io::Result<Self> {
        create_menu(window)?;
        let mut controls = BTreeMap::new();
        let mut entries = Vec::new();
        let buttons = [
            (ADD, "Добавить файлы", 12, 12, 126),
            (REMOVE, "Убрать", 145, 12, 84),
            (CLEAR, "Очистить", 236, 12, 88),
            (UP, "Выше", 332, 12, 70),
            (DOWN, "Ниже", 409, 12, 70),
            (ENGINES, "Движки", 487, 12, 88),
            (HELP, "Руководство", 582, 12, 104),
            (PREVIEW, "Предпросмотр", 12, 171, 120),
            (EXECUTE, "Выполнить", 139, 171, 100),
            (CANCEL, "Отмена", 246, 171, 82),
            (OPEN, "Открыть результат", 335, 171, 144),
            (SAVE_TEMPLATE, "Сохранить маску", 487, 171, 128),
            (RETRY, "Повторить", 622, 171, 86),
        ];
        for (index, label, x, y, width) in buttons {
            let control = create(window, index, "BUTTON", label, WS_TABSTOP)?;
            controls.insert(index, control);
            entries.push((x, y, width, 28, control));
        }
        for (id, label) in [
            (PREVIOUS_DOCUMENT, "← Документ"),
            (NEXT_DOCUMENT, "Документ →"),
            (PREVIOUS_PAGE, "← Страница"),
            (NEXT_PAGE, "Страница →"),
            (ADD_PAGE, "Добавить страницу"),
            (CLOSE_PREVIEW, "Закрыть"),
        ] {
            let control = create(window, id, "BUTTON", label, WS_TABSTOP)?;
            unsafe { ShowWindow(control, SW_HIDE) };
            controls.insert(id, control);
        }
        let preview_picture = create(window, 0, "STATIC", "", SS_BITMAP | SS_CENTERIMAGE)?;
        let preview_caption = create(window, 0, "STATIC", "", 0)?;
        unsafe {
            ShowWindow(preview_picture, SW_HIDE);
            ShowWindow(preview_caption, SW_HIDE);
        }
        for (id, x, width) in [
            (OPERATION, 12, 220),
            (MODE, 240, 240),
            (TEMPLATES, 488, 198),
            (CATEGORY, 272, 210),
        ] {
            let control = create(
                window,
                id,
                "COMBOBOX",
                "",
                WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            )?;
            controls.insert(id, control);
            entries.push((
                x,
                if id == CATEGORY { 207 } else { 50 },
                width,
                260,
                control,
            ));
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
        entries.push((12, 208, 252, 24, search));
        let count = create(window, 0, "STATIC", "", 0)?;
        entries.push((490, 209, 195, 25, count));
        combo(
            controls[&OPERATION],
            &["Переименование", "Конвертация", "Объединение", "Сжатие"],
        );
        let mut labels = [null_mut(); 3];
        let mut parameters = [null_mut(); 3];
        for index in 0..3 {
            labels[index] = create(window, 0, "STATIC", "", 0)?;
            parameters[index] = create(
                window,
                0,
                "EDIT",
                "",
                WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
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
                | WS_HSCROLL
                | (LBS_EXTENDEDSEL | LBS_NOTIFY) as u32,
        )?;
        send(queue, LB_SETHORIZONTALEXTENT, 1600, 0);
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
            controls,
            queue,
            log,
            count,
            preview_picture,
            preview_caption,
            preview: None,
            labels,
            parameters,
            files: Vec::new(),
            visible: Vec::new(),
            marked: BTreeSet::new(),
            output: None,
            active: None,
            update: None,
            retry: None,
            closing: false,
            profile: profile::Profile::load(),
            entries,
        };
        send(
            app.controls[&OPERATION],
            CB_SETCURSEL,
            app.profile.operation(),
            0,
        );
        app.operation_changed();
        app.update_check_menu();
        unsafe { EnableWindow(app.controls[&OPEN], 0) };
        Ok(app)
    }

    fn layout(&self) {
        let mut rect = RECT::default();
        unsafe { GetClientRect(self.window, &mut rect) };
        let width = (rect.right - 24).max(0);
        for &(x, y, w, h, control) in &self.entries {
            unsafe { MoveWindow(control, x, y, w, h, 1) };
        }
        for index in 0..3 {
            let y = 85 + index as i32 * 26;
            unsafe {
                MoveWindow(self.labels[index], 12, y + 3, 235, 22, 1);
                MoveWindow(self.parameters[index], 250, y, (width - 238).max(0), 24, 1);
            }
        }
        let panels = (rect.bottom - 264).max(0);
        let log_height = panels / 3;
        let queue_height = panels - log_height;
        let panel_width = if self.preview.is_some() { 302 } else { 0 };
        unsafe {
            MoveWindow(
                self.queue,
                12,
                240,
                (width - panel_width).max(0),
                queue_height,
                1,
            );
            MoveWindow(
                self.log,
                12,
                250 + queue_height,
                (width - panel_width).max(0),
                log_height,
                1,
            );
            if self.preview.is_some() {
                let x = width - panel_width + 22;
                MoveWindow(self.preview_caption, x, 240, 278, 23, 1);
                for (index, id) in PREVIEW_CONTROLS.iter().enumerate() {
                    MoveWindow(
                        self.controls[id],
                        x + (index as i32 % 2) * 142,
                        267 + (index as i32 / 2) * 29,
                        136,
                        25,
                        1,
                    );
                }
                MoveWindow(
                    self.preview_picture,
                    x,
                    356,
                    278,
                    (rect.bottom - 368).max(0),
                    1,
                );
            }
        }
    }

    fn operation(&self) -> usize {
        selected(self.controls[&OPERATION])
    }

    fn mode(&self) -> usize {
        selected(self.controls[&MODE])
    }

    fn operation_changed(&mut self) {
        self.close_preview();
        let operation = self.operation();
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
    }

    fn refresh_templates(&self) {
        let names = self.profile.template_names();
        let choices: Vec<&str> = std::iter::once("Сохранённые шаблоны")
            .chain(names.iter().map(String::as_str))
            .collect();
        combo(self.controls[&TEMPLATES], &choices);
    }

    fn mode_changed(&self) {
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
            (0, 8) => (
                [
                    "Начало, шаг, разрядность",
                    "Префикс",
                    "Разделитель перед именем",
                ],
                ["1,1,3", "", "_"],
            ),
            (0, _) => (["ymd / dmy", "", ""], ["ymd", "", ""]),
            (1, _) => (
                [
                    "Исходный формат (необязательно)",
                    "Целевой формат",
                    "Папка / рядом / подпапка",
                ],
                ["", "PDF", "подпапка"],
            ),
            (2, 0) => (["Страницы (документ:страница)", "", ""], ["", "", ""]),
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
                    if labels[index].is_empty() {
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
        if self.operation() == 1 {
            set_text(self.parameters[2], &self.profile.conversion_folder());
        } else if self.operation() == 3 && self.mode() == 4 {
            set_text(self.parameters[1], &self.profile.compression_folder());
        }
        self.update_buttons();
    }

    fn update_buttons(&self) {
        let ready = i32::from(self.active.is_none());
        let operations = [
            ADD, REMOVE, CLEAR, UP, DOWN, OPERATION, MODE, EXECUTE, ENGINES, SEARCH, CATEGORY,
        ];
        for index in operations {
            unsafe { EnableWindow(self.controls[&index], ready) };
        }
        for parameter in self.parameters {
            unsafe { EnableWindow(parameter, ready) };
        }
        let rename = self.operation() == 0;
        let mask = rename && self.mode() == 0;
        unsafe {
            EnableWindow(
                self.controls[&PREVIEW],
                ready
                    * i32::from(
                        self.operation() <= 1 || (self.operation() == 2 && self.mode() == 0),
                    ),
            );
            EnableWindow(self.controls[&TEMPLATES], ready * i32::from(rename));
            EnableWindow(self.controls[&SAVE_TEMPLATE], ready * i32::from(mask));
            EnableWindow(self.controls[&CANCEL], 1 - ready);
            EnableWindow(
                self.controls[&RETRY],
                ready * i32::from(self.retry.is_some()),
            );
        }
        if let Some(preview) = &self.preview {
            for (id, available) in [
                (PREVIOUS_DOCUMENT, preview.document > 0),
                (NEXT_DOCUMENT, preview.document + 1 < preview.files.len()),
                (PREVIOUS_PAGE, preview.page > 0),
                (
                    NEXT_PAGE,
                    preview.pages.is_some_and(|pages| preview.page + 1 < pages),
                ),
                (ADD_PAGE, preview.pages.is_some()),
                (CLOSE_PREVIEW, true),
            ] {
                unsafe { EnableWindow(self.controls[&id], ready * i32::from(available)) };
            }
        }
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
        self.visible = queue::visible(
            &self.files,
            &text(self.controls[&SEARCH]),
            selected(self.controls[&CATEGORY]),
        );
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

    fn open_preview(&mut self) -> io::Result<()> {
        let files = self.active_files();
        if files.is_empty()
            || files
                .iter()
                .any(|path| !matches!(formats::for_path(path), Some("PDF" | "DOCX")))
        {
            return Err(io::Error::other(
                "Выберите документы PDF или DOCX для предпросмотра",
            ));
        }
        let preview = preview::Preview::new(files)?;
        self.close_preview();
        self.preview = Some(preview);
        unsafe {
            ShowWindow(self.preview_caption, SW_SHOW);
            ShowWindow(self.preview_picture, SW_SHOW);
            for id in PREVIEW_CONTROLS {
                ShowWindow(self.controls[&id], SW_SHOW);
            }
        }
        self.layout();
        self.request_preview()
    }

    fn close_preview(&mut self) {
        if let Some(mut preview) = self.preview.take() {
            preview.clear_image(self.preview_picture);
            unsafe {
                ShowWindow(self.preview_caption, SW_HIDE);
                ShowWindow(self.preview_picture, SW_HIDE);
                for id in PREVIEW_CONTROLS {
                    ShowWindow(self.controls[&id], SW_HIDE);
                }
            }
            self.layout();
        }
    }

    fn request_preview(&mut self) -> io::Result<()> {
        if let Some(preview) = &mut self.preview {
            preview.clear_image(self.preview_picture);
            set_text(self.preview_caption, "Загрузка страницы…");
            let source = preview.files[preview.document].clone();
            self.active = Some(jobs::start(Job::Preview {
                source,
                page: preview.page,
            })?);
            self.update_buttons();
        }
        Ok(())
    }

    fn navigate_preview(&mut self, command: u16) -> io::Result<()> {
        if let Some(preview) = &mut self.preview {
            match command {
                PREVIOUS_DOCUMENT if preview.document > 0 => {
                    preview.document -= 1;
                    preview.page = 0;
                    preview.pages = None;
                }
                NEXT_DOCUMENT if preview.document + 1 < preview.files.len() => {
                    preview.document += 1;
                    preview.page = 0;
                    preview.pages = None;
                }
                PREVIOUS_PAGE if preview.page > 0 => {
                    preview.page -= 1;
                    preview.pages = None;
                }
                NEXT_PAGE if preview.pages.is_some_and(|pages| preview.page + 1 < pages) => {
                    preview.page += 1;
                    preview.pages = None;
                }
                ADD_PAGE if preview.pages.is_some() => {
                    preview.check(&queue::active(&self.files, &self.visible, &self.marked))?;
                    let mut order = text(self.parameters[0]);
                    if !order.trim().is_empty() {
                        order.push_str(", ");
                    }
                    order.push_str(&format!("{}:{}", preview.document + 1, preview.page + 1));
                    set_text(self.parameters[0], &order);
                    return Ok(());
                }
                _ => return Ok(()),
            }
            self.request_preview()?;
        }
        Ok(())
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
        let [first, second, third] = values;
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
                let values: Vec<_> = first.split(',').collect();
                let [start, step, digits] = values.as_slice() else {
                    return Err(io::Error::other(
                        "Укажите начало, шаг и разрядность через запятую",
                    ));
                };
                Rule::Sequence {
                    start: number(start)?,
                    step: number(step)?,
                    digits: number(digits)?,
                    prefix: second.clone(),
                    separator: third.clone(),
                    keep_name: true,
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
                let target = second.trim().to_ascii_uppercase();
                let family = match self.mode() {
                    1 => Some(Family::Document),
                    2 => Some(Family::Presentation),
                    3 => Some(Family::Spreadsheet),
                    4 => Some(Family::Image),
                    _ => None,
                };
                let source = if first.trim().is_empty() {
                    None
                } else {
                    Some(first.trim().to_ascii_uppercase())
                };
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
                let pages = if self.mode() == 0 {
                    page_order(first)?
                } else {
                    Vec::new()
                };
                if !pages.is_empty()
                    && let Some(preview) = &self.preview
                {
                    preview.check(&files)?;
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
        if self.active.is_some() && !matches!(id, CANCEL | OPEN | HELP) {
            return Ok(());
        }
        match id {
            ADD => self.add(native::dialog(self.window, None)?),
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
            OPERATION if event == CBN_SELCHANGE as u16 => self.operation_changed(),
            MODE if event == CBN_SELCHANGE as u16 => {
                self.close_preview();
                self.mode_changed();
            }
            SEARCH if event == EN_CHANGE as u16 => self.refresh_queue(),
            CATEGORY if event == CBN_SELCHANGE as u16 => self.refresh_queue(),
            FILE_QUEUE if event == LBN_SELCHANGE as u16 => self.sync_selection(),
            TEMPLATES if event == CBN_SELCHANGE as u16 => {
                if let Some(index) = selected(self.controls[&TEMPLATES]).checked_sub(1)
                    && let Some(preset) = self.profile.template_at(index)
                {
                    send(self.controls[&MODE], CB_SETCURSEL, preset.mode, 0);
                    self.mode_changed();
                    for (field, value) in self.parameters.into_iter().zip(&preset.values) {
                        set_text(field, value);
                    }
                }
            }
            SAVE_TEMPLATE => {
                let mask = text(self.parameters[0]);
                Template::parse(&mask)?;
                self.profile.store_mask(&mask)?;
                self.refresh_templates();
                self.append("Маска сохранена");
            }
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
            PREVIEW if self.operation() == 2 && self.mode() == 0 => self.open_preview()?,
            PREVIOUS_DOCUMENT | NEXT_DOCUMENT | PREVIOUS_PAGE | NEXT_PAGE | ADD_PAGE => {
                self.navigate_preview(id)?
            }
            CLOSE_PREVIEW => self.close_preview(),
            EXECUTE | PREVIEW => {
                if let Some(job) = self.prepare(id == PREVIEW)? {
                    if self.operation() == 1 {
                        self.profile.remember_conversion(&text(self.parameters[2]));
                    }
                    if self.operation() == 3 && self.mode() == 4 {
                        self.profile.remember_compression(&text(self.parameters[1]));
                    }
                    self.active = Some(jobs::start(job)?);
                    self.retry = None;
                    self.update_buttons();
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
                self.update_check_menu();
            }
            CANCEL => self.cancel(),
            RETRY => {
                if let Some(job) = self.retry.take() {
                    self.active = Some(jobs::start(*job)?);
                    self.update_buttons();
                }
            }
            HELP => native::open(
                self.window,
                Path::new("https://vsemirka200.github.io/multifora/guide/quick-start/"),
            )?,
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
            _ => {}
        }
        Ok(())
    }

    fn cancel(&self) {
        if let Some(active) = &self.active {
            active.cancelled.store(true, Ordering::Relaxed);
        }
    }

    fn update_check_menu(&self) {
        let flags = MF_BYCOMMAND
            | if self.profile.flag("auto_check_updates") {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        unsafe { CheckMenuItem(GetMenu(self.window), u32::from(AUTO_UPDATE_CHECK), flags) };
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
        while let Some(active) = &self.active {
            let event = match active.receiver.try_recv() {
                Ok(event) => event,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Event::Done,
            };
            match event {
                Event::Log(line) => self.append(&line),
                Event::Output(output) => {
                    self.append(&format!("Готово — {}", output.path.display()));
                    for warning in output.warnings {
                        self.append(&warning);
                    }
                    self.output = Some(output.path);
                    unsafe { EnableWindow(self.controls[&OPEN], 1) };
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
                    self.refresh_queue();
                    if let Some((_, path)) = paths.last() {
                        self.output = Some(path.clone());
                        unsafe { EnableWindow(self.controls[&OPEN], 1) };
                    }
                }
                Event::Retry(job) => self.retry = Some(job),
                Event::Update(release) => self.update = Some(UpdateAction::Available(release)),
                Event::Installer(installer) => {
                    self.update = Some(UpdateAction::Installer(installer))
                }
                Event::Preview(frame) => {
                    if let Some(preview) = &mut self.preview
                        && let Err(error) =
                            preview.display(self.preview_picture, self.preview_caption, frame)
                    {
                        self.append(&error.to_string());
                    }
                }
                Event::Done => {
                    self.active = None;
                    if self
                        .preview
                        .as_ref()
                        .is_some_and(|preview| preview.pages.is_none())
                    {
                        set_text(self.preview_caption, "Страница недоступна · см. журнал");
                    }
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

fn create_menu(window: HWND) -> io::Result<()> {
    let menu = unsafe { CreateMenu() };
    if menu.is_null() {
        return Err(io::Error::last_os_error());
    }
    let groups = [
        (
            "Windows",
            [
                (REGISTER_MENU, "Добавить команду в Проводник"),
                (UNREGISTER_MENU, "Удалить команду из Проводника"),
                (DESKTOP_SHORTCUT, "Создать ярлык на рабочем столе"),
                (START_SHORTCUT, "Создать ярлык в меню «Пуск»"),
            ]
            .as_slice(),
        ),
        (
            "Шаблоны",
            [
                (IMPORT_TEMPLATES, "Импортировать шаблоны JSON"),
                (EXPORT_TEMPLATES, "Экспортировать шаблоны JSON"),
            ]
            .as_slice(),
        ),
        (
            "Обновления",
            [
                (CHECK_UPDATE, "Проверить обновления"),
                (AUTO_UPDATE_CHECK, "Проверять при запуске"),
            ]
            .as_slice(),
        ),
    ];
    for (name, commands) in groups {
        if let Err(error) = append_menu(menu, name, commands) {
            unsafe { DestroyMenu(menu) };
            return Err(error);
        }
    }
    if unsafe { SetMenu(window, menu) } == 0 {
        let error = io::Error::last_os_error();
        unsafe { DestroyMenu(menu) };
        return Err(error);
    }
    Ok(())
}

fn append_menu(menu: HMENU, name: &str, commands: &[(u16, &str)]) -> io::Result<()> {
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
    if unsafe { AppendMenuW(menu, MF_POPUP, popup as usize, wide(name).as_ptr()) } == 0 {
        let error = io::Error::last_os_error();
        unsafe {
            DestroyMenu(popup);
        }
        return Err(error);
    }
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

fn page_order(value: &str) -> io::Result<Vec<(usize, usize)>> {
    value
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            let (source, page) = value
                .split_once(':')
                .ok_or_else(|| io::Error::other("Укажите страницы в формате 1:1, 2:3"))?;
            let index = |value| {
                number::<usize>(value)?
                    .checked_sub(1)
                    .ok_or_else(|| io::Error::other("Нумерация начинается с 1"))
            };
            Ok((index(source)?, index(page)?))
        })
        .collect()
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
            WM_DROPFILES => {
                app.add(native::drop_paths(wparam as HDROP));
                return 0;
            }
            WM_TIMER => {
                app.receive();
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
                app.close_preview();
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
    let descriptor = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hIcon: unsafe { LoadIconW(null_mut(), IDI_APPLICATION) },
        hbrBackground: 16usize as _,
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
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            920,
            660,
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
        unsafe { DestroyWindow(window) };
        return Ok(());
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
            MoveWindow(window, x, y, width, height, 1);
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
                let command = match msg.wParam {
                    0x70 => Some(HELP),
                    0x74 => Some(EXECUTE),
                    0x1b => Some(CANCEL),
                    _ => None,
                };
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
