use super::*;

const SECTIONS: [u16; 4] = [180, 181, 182, 183];
const GUIDE: u16 = 184;
const REPORT: u16 = 185;
const ABOUT: u16 = 186;
const JOURNAL: u16 = 187;

const GENERAL: &[(u16, &str)] = &[
    (THEME_SYSTEM, "Как в системе"),
    (THEME_DARK, "Тёмная"),
    (THEME_LIGHT, "Светлая"),
    (AUTO_UPDATE_CHECK, "Проверять обновления при запуске"),
    (CHECK_UPDATE, "Проверить обновления"),
];
const QUEUE: &[(u16, &str)] = &[
    (AUTO_CLEAR, "Включить автоочистку очереди"),
    (CLEAR_BY_OPERATION[0].0, CLEAR_BY_OPERATION[0].2),
    (CLEAR_BY_OPERATION[1].0, CLEAR_BY_OPERATION[1].2),
    (CLEAR_BY_OPERATION[2].0, CLEAR_BY_OPERATION[2].2),
];
const WINDOWS: &[(u16, &str)] = &[
    (REGISTER_MENU, "Добавить команду в Проводник"),
    (UNREGISTER_MENU, "Удалить команду из Проводника"),
    (DESKTOP_SHORTCUT, "Создать ярлык на рабочем столе"),
    (START_SHORTCUT, "Создать ярлык в меню «Пуск»"),
];
const ARTCRAFT: &[(u16, &str)] = &[(ENGINES, "Проверить и установить движки")];
const RESOURCES: &[(u16, &str)] = &[
    (GUIDE, "Руководство"),
    (CHECK_UPDATE, "Проверить обновления"),
    (JOURNAL, "Журнал операций"),
    (REPORT, "Сообщить об ошибке"),
    (ABOUT, "О программе"),
];
const GROUPS: [&[(u16, &str)]; 5] = [GENERAL, QUEUE, WINDOWS, ARTCRAFT, RESOURCES];
const TITLES: [&str; 5] = [
    "Основные настройки",
    "Очередь файлов",
    "Интеграция с Windows",
    "Движки ArtCraft",
    "Справка",
];

pub(super) struct Pages {
    title: HWND,
    subtitle: HWND,
    buttons: BTreeMap<u16, HWND>,
    hidden: Vec<HWND>,
    current: Option<usize>,
    settings: usize,
}

impl Pages {
    pub fn new(window: HWND) -> io::Result<Self> {
        let title = create(window, 0, "STATIC", "", 0)?;
        let subtitle = create(window, 0, "STATIC", "", 0)?;
        let mut buttons = BTreeMap::new();
        let navigation =
            SECTIONS
                .into_iter()
                .zip(["Основные", "Очередь файлов", "Windows", "Движки"]);
        for (id, label) in navigation.chain(GROUPS.iter().flat_map(|group| group.iter().copied())) {
            if let std::collections::btree_map::Entry::Vacant(slot) = buttons.entry(id) {
                slot.insert(create(
                    window,
                    id,
                    "BUTTON",
                    label,
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                )?);
            }
        }
        let pages = Self {
            title,
            subtitle,
            buttons,
            hidden: Vec::new(),
            current: None,
            settings: 0,
        };
        for control in pages.controls() {
            unsafe { ShowWindow(control, SW_HIDE) };
        }
        Ok(pages)
    }

    pub fn controls(&self) -> impl Iterator<Item = HWND> + '_ {
        [self.title, self.subtitle]
            .into_iter()
            .chain(self.buttons())
    }

    pub fn buttons(&self) -> impl Iterator<Item = HWND> + '_ {
        self.buttons.values().copied()
    }

    pub fn active(&self) -> bool {
        self.current.is_some()
    }

    pub fn selected(&self, id: u16) -> bool {
        matches!(
            (id, self.current),
            (SETTINGS, Some(0..=3)) | (HELP, Some(4))
        )
    }

    pub fn role(&self, id: u16, app: &App) -> Option<appearance::Role> {
        self.buttons.get(&id)?;
        let selected = match id {
            THEME_SYSTEM => app.style.mode == appearance::Mode::System,
            THEME_LIGHT => app.style.mode == appearance::Mode::Light,
            THEME_DARK => app.style.mode == appearance::Mode::Dark,
            AUTO_CLEAR => app.profile.auto_clear_master(),
            AUTO_UPDATE_CHECK => app.profile.flag("auto_check_updates"),
            _ => {
                SECTIONS.get(self.settings) == Some(&id)
                    || CLEAR_BY_OPERATION.iter().any(|&(command, key, _)| {
                        command == id && app.profile.auto_clear_operation(key)
                    })
            }
        };
        Some(appearance::Role::Choice(selected))
    }

    pub fn open(&mut self, id: u16, workspace: impl IntoIterator<Item = HWND>) {
        self.current = Some(match id {
            SETTINGS => self.settings,
            HELP => 4,
            _ => {
                self.settings = SECTIONS
                    .iter()
                    .position(|&section| section == id)
                    .unwrap_or(0);
                self.settings
            }
        });
        for control in workspace {
            if unsafe { GetWindowLongW(control, GWL_STYLE) } as u32 & WS_VISIBLE != 0 {
                self.hidden.push(control);
                unsafe { ShowWindow(control, SW_HIDE) };
            }
        }
    }

    pub fn close(&mut self) {
        self.current = None;
        for control in self.controls() {
            unsafe { ShowWindow(control, SW_HIDE) };
        }
        for control in self.hidden.drain(..) {
            unsafe { ShowWindow(control, SW_SHOW) };
        }
    }

    pub fn layout(&self, style: &appearance::Style, area: &RECT, busy: bool) {
        let Some(page) = self.current else { return };
        let px = |value| style.px(value);
        let place = |control, x, y, w, h| unsafe {
            MoveWindow(control, px(x), px(y), w, px(h), 0);
            ShowWindow(control, SW_SHOW);
        };
        let x = if page == 4 { 24 } else { 249 };
        let width = area.right - px(x + 24);
        for (index, id) in SECTIONS.into_iter().enumerate() {
            if page == 4 {
                unsafe { ShowWindow(self.buttons[&id], SW_HIDE) };
            } else {
                place(self.buttons[&id], 27, 68 + index as i32 * 46, px(188), 36);
            }
        }
        set_text(self.title, TITLES[page]);
        set_text(
            self.subtitle,
            if page == 4 {
                "Руководство, обслуживание приложения и сведения о проекте."
            } else {
                "Изменения сохраняются автоматически."
            },
        );
        place(self.title, x, 55, width, 28);
        place(self.subtitle, x, 89, width, 25);
        style.page_title(self.title);
        for (&id, &control) in &self.buttons {
            if !SECTIONS.contains(&id) && !GROUPS[page].iter().any(|&(command, _)| command == id) {
                unsafe { ShowWindow(control, SW_HIDE) };
            }
        }
        for (index, &(id, _)) in GROUPS[page].iter().enumerate() {
            let control = self.buttons[&id];
            if page == 0 && index < 3 {
                let column = (width - px(16)) / 3;
                let left = px(x) + index as i32 * (column + px(8));
                unsafe {
                    MoveWindow(control, left, px(125), column, px(55), 0);
                    ShowWindow(control, SW_SHOW);
                }
            } else {
                let y = if page == 0 {
                    199 + (index as i32 - 3) * 47
                } else {
                    125 + index as i32 * 47
                };
                place(control, x, y, width, 38);
            }
            unsafe {
                EnableWindow(
                    control,
                    i32::from(!busy || matches!(id, JOURNAL | GUIDE | REPORT | ABOUT)),
                )
            };
        }
    }

    pub fn sidebar(&self, area: &RECT, style: &appearance::Style) -> Option<RECT> {
        matches!(self.current, Some(0..=3)).then(|| RECT {
            left: style.px(12),
            top: style.px(47),
            right: style.px(230),
            bottom: area.bottom - style.px(16),
        })
    }
}

pub(super) fn handles(id: u16) -> bool {
    matches!(id, SETTINGS | HELP) || SECTIONS.contains(&id)
}

pub(super) fn action(app: &mut App, id: u16) -> io::Result<()> {
    match id {
        GUIDE | REPORT => native::open(
            app.window,
            Path::new(if id == GUIDE {
                "https://vsemirka200.github.io/multifora/guide/quick-start/"
            } else {
                "https://github.com/VseMirka200/multifora/issues"
            }),
        )?,
        ABOUT => {
            message(
                app.window,
                concat!(
                    "Мультифора ",
                    env!("CARGO_PKG_VERSION"),
                    "\nПакетная обработка файлов с ArtCraft."
                ),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        JOURNAL => {
            app.close_page();
            if !app.show_details {
                app.command(DETAILS, 0)?;
            }
        }
        _ => {}
    }
    Ok(())
}
