use super::native::{send, text, wide};
use resvg::{tiny_skia, usvg};
use std::collections::BTreeMap;
use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    System,
    Light,
    Dark,
}

impl Mode {
    pub fn from_setting(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn dark(self) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::System => {
                let mut value = 1u32;
                let mut length = size_of::<u32>() as u32;
                let status = unsafe {
                    RegGetValueW(
                        HKEY_CURRENT_USER,
                        wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
                            .as_ptr(),
                        wide("AppsUseLightTheme").as_ptr(),
                        RRF_RT_REG_DWORD,
                        null_mut(),
                        (&mut value as *mut u32).cast(),
                        &mut length,
                    )
                };
                status == 0 && value == 0
            }
        }
    }
}

const fn rgb(hex: u32) -> COLORREF {
    ((hex & 0x00ff0000) >> 16) | (hex & 0x0000ff00) | ((hex & 0x000000ff) << 16)
}

struct Palette {
    window: COLORREF,
    nav: COLORREF,
    surface: COLORREF,
    raised: COLORREF,
    text: COLORREF,
    muted: COLORREF,
    accent: COLORREF,
    ink: COLORREF,
    border: COLORREF,
    selection: COLORREF,
    alternate: COLORREF,
    selected_text: COLORREF,
    hover: COLORREF,
}

impl Palette {
    const LIGHT: Self = Self {
        window: rgb(0xf3f5f8),
        nav: rgb(0xffffff),
        surface: rgb(0xffffff),
        raised: rgb(0xe6eaf0),
        text: rgb(0x202832),
        muted: rgb(0x596474),
        accent: rgb(0x2862b8),
        ink: rgb(0xffffff),
        border: rgb(0xc9d0dc),
        selection: rgb(0xe5eefc),
        alternate: rgb(0xf4f6f9),
        selected_text: rgb(0x202832),
        hover: rgb(0xd8e3f2),
    };
    const DARK: Self = Self {
        window: rgb(0x191b20),
        nav: rgb(0x14161a),
        surface: rgb(0x22252c),
        raised: rgb(0x2b3039),
        text: rgb(0xf2f4f7),
        muted: rgb(0xa7b0bf),
        accent: rgb(0x95b9ff),
        ink: rgb(0x14243e),
        border: rgb(0x383e48),
        selection: rgb(0x293b57),
        alternate: rgb(0x252932),
        selected_text: rgb(0xf2f4f7),
        hover: rgb(0x373f52),
    };

    fn high_contrast() -> Option<Self> {
        let mut settings = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let enabled = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                settings.cbSize,
                (&mut settings as *mut HIGHCONTRASTW).cast(),
                0,
            )
        };
        if enabled == 0 || settings.dwFlags & HCF_HIGHCONTRASTON == 0 {
            return None;
        }
        let color = |index| unsafe { GetSysColor(index) };
        Some(Self {
            window: color(COLOR_WINDOW),
            nav: color(COLOR_WINDOW),
            surface: color(COLOR_WINDOW),
            raised: color(COLOR_BTNFACE),
            text: color(COLOR_WINDOWTEXT),
            muted: color(COLOR_GRAYTEXT),
            accent: color(COLOR_HIGHLIGHT),
            ink: color(COLOR_HIGHLIGHTTEXT),
            border: color(COLOR_WINDOWTEXT),
            selection: color(COLOR_HIGHLIGHT),
            alternate: color(COLOR_WINDOW),
            selected_text: color(COLOR_HIGHLIGHTTEXT),
            hover: color(COLOR_BTNFACE),
        })
    }
}

struct GdiObject(HGDIOBJ);

impl GdiObject {
    fn checked(item: HGDIOBJ) -> io::Result<Self> {
        if item.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(item))
    }
}

impl Drop for GdiObject {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

pub(super) enum Role {
    Normal,
    Primary,
    Tab(bool),
    Choice(bool),
}

pub(super) struct Style {
    pub mode: Mode,
    pub dpi: u32,
    dark_title: bool,
    colors: Palette,
    window: GdiObject,
    surface: GdiObject,
    body: GdiObject,
    caption: GdiObject,
    strong: GdiObject,
    title: GdiObject,
    log: GdiObject,
    icons: BTreeMap<u16, tiny_skia::Pixmap>,
    hot: HWND,
}

fn font(family: &str, height: i32, weight: u32) -> io::Result<GdiObject> {
    GdiObject::checked(unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            CLEARTYPE_QUALITY.into(),
            DEFAULT_PITCH.into(),
            wide(family).as_ptr(),
        )
    })
}

impl Style {
    pub fn new(mode: Mode, dpi: u32) -> io::Result<Self> {
        let dark = mode.dark();
        let high_contrast = Palette::high_contrast();
        let dark_title = dark && high_contrast.is_none();
        let colors = high_contrast.unwrap_or(if dark { Palette::DARK } else { Palette::LIGHT });
        let size = |value| scale(dpi, value);
        Ok(Self {
            mode,
            dpi,
            dark_title,
            window: GdiObject::checked(unsafe { CreateSolidBrush(colors.window) })?,
            surface: GdiObject::checked(unsafe { CreateSolidBrush(colors.surface) })?,
            colors,
            body: font("Segoe UI", size(14), FW_NORMAL)?,
            caption: font("Segoe UI", size(13), FW_NORMAL)?,
            strong: font("Segoe UI", size(14), FW_SEMIBOLD)?,
            title: font("Segoe UI", size(22), FW_SEMIBOLD)?,
            log: font("Consolas", size(13), FW_NORMAL)?,
            icons: BTreeMap::new(),
            hot: null_mut(),
        })
    }

    pub fn px(&self, value: i32) -> i32 {
        scale(self.dpi, value)
    }

    pub fn load_icons(&mut self, sources: &[(u16, &str)]) {
        let size = self.px(16) as u32;
        for &(id, svg) in sources {
            let Ok(svg) = usvg::Tree::from_str(svg, &usvg::Options::default()) else {
                continue;
            };
            let Some(mut icon) = tiny_skia::Pixmap::new(size, size) else {
                continue;
            };
            let factor = size as f32 / svg.size().width().max(svg.size().height());
            resvg::render(
                &svg,
                tiny_skia::Transform::from_scale(factor, factor),
                &mut icon.as_mut(),
            );
            self.icons.insert(id, icon);
        }
    }

    pub fn has_icons(&self, count: usize) -> bool {
        self.icons.len() == count
            && self
                .icons
                .values()
                .all(|icon| icon.pixels().iter().any(|pixel| pixel.alpha() > 0))
    }

    pub fn check_primary_button(&self, window: HWND, id: u16) -> io::Result<()> {
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        if dc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let width = self.px(140);
        let height = self.px(34);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = GdiObject::checked(unsafe {
            CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0)
        });
        let result = bitmap.and_then(|bitmap| {
            let previous = unsafe { SelectObject(dc, bitmap.0) };
            let item = DRAWITEMSTRUCT {
                CtlType: ODT_BUTTON,
                CtlID: u32::from(id),
                hwndItem: window,
                hDC: dc,
                rcItem: RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                ..Default::default()
            };
            self.button(&item, Role::Primary);
            let pixel = unsafe { GetPixel(dc, width - self.px(10), height - self.px(9)) };
            unsafe { SelectObject(dc, previous) };
            if pixel != self.colors.accent {
                return Err(io::Error::other(
                    "Кнопка не отрисована с цветом активной темы",
                ));
            }
            Ok(())
        });
        unsafe { DeleteDC(dc) };
        result
    }

    pub fn fonts(&self, controls: impl IntoIterator<Item = HWND>, log: HWND, caption: HWND) {
        for control in controls {
            let font = if control == log {
                &self.log
            } else if control == caption {
                &self.caption
            } else {
                &self.body
            };
            send(control, WM_SETFONT, font.0 as WPARAM, 1);
        }
    }

    pub fn chrome(&self, window: HWND) {
        let dark = i32::from(self.dark_title);
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                size_of::<i32>() as u32,
            )
        };
    }

    pub fn page_title(&self, window: HWND) {
        send(window, WM_SETFONT, self.title.0 as WPARAM, 0);
    }

    pub fn thumbnail_colors(&self, window: HWND) {
        use windows_sys::Win32::UI::Controls::{
            LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR,
        };
        send(window, LVM_SETBKCOLOR, 0, self.colors.surface as LPARAM);
        send(window, LVM_SETTEXTBKCOLOR, 0, self.colors.surface as LPARAM);
        send(window, LVM_SETTEXTCOLOR, 0, self.colors.text as LPARAM);
    }

    pub fn page_card(
        &self,
        event: &windows_sys::Win32::UI::Controls::NMCUSTOMDRAW,
        area: &RECT,
        label: &str,
        subtitle: &str,
        text_left: i32,
    ) {
        use windows_sys::Win32::UI::Controls::{CDIS_FOCUS, CDIS_SELECTED};
        let c = &self.colors;
        let selected = event.uItemState & CDIS_SELECTED != 0;
        let focused = event.uItemState & CDIS_FOCUS != 0;
        rounded(
            event.hdc,
            area,
            if selected { c.selection } else { c.window },
            if selected || focused {
                c.accent
            } else {
                c.border
            },
            self.px(8),
            1,
        );
        let middle = (area.top + area.bottom) / 2;
        for (text, top, foreground) in [
            (label, middle - self.px(22), c.text),
            (subtitle, middle, c.muted),
        ] {
            let mut bounds = RECT {
                left: text_left,
                right: area.right - self.px(8),
                top,
                bottom: top + self.px(20),
            };
            self.draw_text(
                event.hdc,
                text,
                &mut bounds,
                foreground,
                &self.body,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
    }

    pub fn erase(&self, dc: HDC, area: &RECT, card: Option<&RECT>) {
        unsafe { FillRect(dc, area, self.window.0) };
        let header = RECT {
            bottom: area.bottom.min(self.px(34)),
            ..*area
        };
        fill(dc, &header, self.colors.nav);
        let separator = RECT {
            top: header.bottom.saturating_sub(1),
            ..header
        };
        fill(dc, &separator, self.colors.border);
        if let Some(card) = card {
            rounded(
                dc,
                card,
                self.colors.surface,
                self.colors.border,
                self.px(8),
                1,
            );
        }
    }

    pub fn control_color(&self, dc: HDC, field: bool, muted: bool) -> LPARAM {
        let c = &self.colors;
        unsafe {
            SetTextColor(dc, if muted { c.muted } else { c.text });
            SetBkColor(dc, if field { c.surface } else { c.window });
        }
        if field {
            self.surface.0 as LPARAM
        } else {
            self.window.0 as LPARAM
        }
    }

    pub fn refresh_hover(&mut self, buttons: impl IntoIterator<Item = HWND>) {
        let mut position = POINT::default();
        let hovered = if unsafe { GetCursorPos(&mut position) } != 0 {
            unsafe { WindowFromPoint(position) }
        } else {
            null_mut()
        };
        let hot = buttons
            .into_iter()
            .find(|&window| window == hovered)
            .unwrap_or(null_mut());
        if hot != self.hot {
            for window in [self.hot, hot] {
                if !window.is_null() {
                    unsafe { InvalidateRect(window, null(), 0) };
                }
            }
            self.hot = hot;
        }
    }

    pub fn button(&self, item: &DRAWITEMSTRUCT, role: Role) {
        let c = &self.colors;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let focus = item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0;
        let hover = item.hwndItem == self.hot || item.itemState & ODS_HOTLIGHT != 0;
        let tab = matches!(role, Role::Tab(_));
        let base = if tab { c.nav } else { c.window };
        fill(item.hDC, &item.rcItem, base);
        let (bg, fg, border) = if disabled {
            (c.raised, c.muted, c.border)
        } else {
            match role {
                Role::Primary => {
                    let bg = if pressed {
                        blend(c.accent, c.ink, 30)
                    } else if hover {
                        blend(c.accent, c.ink, 18)
                    } else {
                        c.accent
                    };
                    (bg, c.ink, if focus { c.text } else { bg })
                }
                Role::Tab(true) => (c.nav, c.text, c.nav),
                Role::Tab(false) => (
                    if hover || pressed { c.hover } else { c.nav },
                    c.muted,
                    if focus { c.accent } else { c.nav },
                ),
                Role::Choice(true) => (c.selection, c.accent, c.accent),
                Role::Choice(false) => (
                    if hover { c.hover } else { c.surface },
                    c.text,
                    if focus { c.accent } else { c.border },
                ),
                Role::Normal => (
                    if pressed {
                        c.selection
                    } else if hover {
                        c.hover
                    } else {
                        c.raised
                    },
                    c.text,
                    if focus { c.accent } else { c.border },
                ),
            }
        };
        if tab {
            fill(item.hDC, &item.rcItem, if disabled { c.nav } else { bg });
            if matches!(role, Role::Tab(true)) || focus {
                let line = RECT {
                    top: item.rcItem.bottom - self.px(2),
                    ..item.rcItem
                };
                fill(item.hDC, &line, c.accent);
            }
        } else {
            rounded(
                item.hDC,
                &item.rcItem,
                bg,
                border,
                self.px(10),
                if focus { self.px(2) } else { 1 },
            );
        }
        let strong = matches!(role, Role::Primary | Role::Tab(true));
        let label = text(item.hwndItem);
        let mut area = item.rcItem;
        area.left += self.px(6);
        area.right -= self.px(6);
        if !tab && let Some(icon) = self.icons.get(&(item.CtlID as u16)) {
            let gap = self.px(5);
            let size = icon.width() as i32;
            let font = if strong { &self.strong } else { &self.body };
            let mut measure = area;
            self.draw_text(
                item.hDC,
                &label,
                &mut measure,
                fg,
                font,
                DT_SINGLELINE | DT_CALCRECT,
            );
            let width = measure.right - measure.left;
            let x = area.left + ((area.right - area.left - width - size - gap) / 2).max(0);
            let y = area.top + (area.bottom - area.top - size) / 2;
            draw_icon(item.hDC, icon, x, y, fg, bg);
            area.left = x + size + gap;
            self.draw_text(
                item.hDC,
                &label,
                &mut area,
                fg,
                font,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        } else {
            self.draw_text(
                item.hDC,
                &label,
                &mut area,
                fg,
                if strong { &self.strong } else { &self.body },
                DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
    }

    pub fn preview_background(&self, item: &DRAWITEMSTRUCT) {
        fill(item.hDC, &item.rcItem, self.colors.nav);
        rounded(
            item.hDC,
            &item.rcItem,
            self.colors.surface,
            self.colors.border,
            self.px(7),
            1,
        );
    }

    pub fn print_edit(&self, dc: HDC, area: &RECT, text: &str, cue: bool) {
        let c = &self.colors;
        rounded(dc, area, c.surface, c.border, self.px(8), 1);
        let mut bounds = RECT {
            left: area.left + self.px(5),
            right: area.right - self.px(5),
            ..*area
        };
        self.draw_text(
            dc,
            text,
            &mut bounds,
            if cue { c.muted } else { c.text },
            &self.body,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }

    pub fn combo(&self, dc: HDC, area: &RECT, text: &str, focus: bool, enabled: bool) {
        let c = &self.colors;
        fill(dc, area, c.surface);
        rounded(
            dc,
            area,
            c.raised,
            if focus { c.accent } else { c.border },
            self.px(8),
            1,
        );
        let foreground = if enabled { c.text } else { c.muted };
        let mut label = RECT {
            left: area.left + self.px(10),
            right: area.right - self.px(26),
            ..*area
        };
        self.draw_text(
            dc,
            text,
            &mut label,
            foreground,
            &self.body,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        let x = area.right - self.px(14);
        let y = (area.top + area.bottom) / 2;
        let arrow = [
            POINT {
                x: x - self.px(4),
                y: y - self.px(2),
            },
            POINT {
                x,
                y: y + self.px(2),
            },
            POINT {
                x: x + self.px(4),
                y: y - self.px(2),
            },
        ];
        if let Ok(pen) = GdiObject::checked(unsafe { CreatePen(PS_SOLID, self.px(1), foreground) })
        {
            unsafe {
                let old = SelectObject(dc, pen.0);
                Polyline(dc, arrow.as_ptr(), arrow.len() as i32);
                SelectObject(dc, old);
            }
        }
    }

    pub fn card_label(&self, dc: HDC) -> LPARAM {
        unsafe {
            SetTextColor(dc, self.colors.text);
            SetBkColor(dc, self.colors.surface);
        }
        self.surface.0 as LPARAM
    }

    pub fn queue_row(
        &self,
        item: &DRAWITEMSTRUCT,
        cells: [&str; 3],
        checked: bool,
        header: bool,
        compact: bool,
    ) {
        let c = &self.colors;
        let area = item.rcItem;
        let bg = if header {
            c.nav
        } else if item.itemID % 2 == 1 {
            c.alternate
        } else {
            c.surface
        };
        fill(item.hDC, &area, bg);
        let size = self.px(15);
        let offset = self.px(9);
        let top = area.top + (area.bottom - area.top - size) / 2;
        let checkbox = RECT {
            left: area.left + offset,
            right: area.left + offset + size,
            top,
            bottom: top + size,
        };
        rounded(
            item.hDC,
            &checkbox,
            if checked { c.accent } else { bg },
            if checked { c.accent } else { c.muted },
            self.px(5),
            1,
        );
        if checked {
            let mut glyph = checkbox;
            self.draw_text(
                item.hDC,
                "✓",
                &mut glyph,
                c.ink,
                &self.strong,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        let start = area.left + self.px(34);
        let width = (area.right - start).max(0);
        let edges = if compact {
            [start, start + width * 72 / 100, area.right, area.right]
        } else {
            [
                start,
                start + width * 25 / 100,
                start + width * 67 / 100,
                area.right,
            ]
        };
        let columns = if compact { 2 } else { cells.len() };
        for (index, cell) in cells.into_iter().take(columns).enumerate() {
            let mut column = RECT {
                left: edges[index] + self.px(6),
                right: edges[index + 1] - self.px(4),
                ..area
            };
            if header {
                let separator = RECT {
                    left: edges[index],
                    right: edges[index] + 1,
                    ..area
                };
                fill(item.hDC, &separator, c.border);
            }
            self.draw_text(
                item.hDC,
                cell,
                &mut column,
                c.text,
                if header { &self.strong } else { &self.body },
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
            let line = RECT {
                bottom: area.top + 1,
                ..area
            };
            fill(item.hDC, &line, c.accent);
        }
    }

    pub fn empty_queue(&self, item: &DRAWITEMSTRUCT, filtered: bool) {
        self.preview_background(item);
        let mut caption = item.rcItem;
        let title = if filtered {
            "Нет подходящих файлов"
        } else {
            "Перетащите файлы или папки сюда"
        };
        self.draw_text(
            item.hDC,
            title,
            &mut caption,
            self.colors.text,
            &self.strong,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER,
        );
    }

    pub fn row(&self, item: &DRAWITEMSTRUCT, label: &str, path: Option<&str>, alternating: bool) {
        let c = &self.colors;
        let selected = item.itemState & ODS_SELECTED != 0;
        let fg = if selected {
            c.selected_text
        } else if item.itemState & ODS_DISABLED != 0 {
            c.muted
        } else {
            c.text
        };
        let bg = if selected {
            c.selection
        } else if alternating {
            c.alternate
        } else {
            c.surface
        };
        fill(item.hDC, &item.rcItem, bg);
        let mut label_area = RECT {
            left: item.rcItem.left + self.px(8),
            right: item.rcItem.right - self.px(8),
            ..item.rcItem
        };
        if let Some(path) = path {
            let divider = label_area.left + (label_area.right - label_area.left) * 55 / 100;
            let mut path_area = RECT {
                left: divider + self.px(10),
                ..label_area
            };
            label_area.right = divider;
            self.draw_text(
                item.hDC,
                path,
                &mut path_area,
                if selected { fg } else { c.muted },
                &self.caption,
                DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS,
            );
        }
        self.draw_text(
            item.hDC,
            label,
            &mut label_area,
            fg,
            &self.body,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
            let outline = unsafe { CreateSolidBrush(c.accent) };
            if !outline.is_null() {
                unsafe {
                    FrameRect(item.hDC, &item.rcItem, outline);
                    DeleteObject(outline);
                }
            }
        }
    }

    fn draw_text(
        &self,
        dc: HDC,
        label: &str,
        rect: &mut RECT,
        color: COLORREF,
        font: &GdiObject,
        flags: u32,
    ) {
        let label = wide(label);
        unsafe {
            let previous = SelectObject(dc, font.0);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                label.as_ptr(),
                (label.len() - 1) as i32,
                rect,
                flags | DT_NOPREFIX,
            );
            SelectObject(dc, previous);
        }
    }
}

fn scale(dpi: u32, value: i32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn blend(base: COLORREF, overlay: COLORREF, weight: u32) -> COLORREF {
    [0, 8, 16]
        .into_iter()
        .map(|shift| {
            let channel = |color: COLORREF| (color >> shift) & 255u32;
            ((channel(base) * (100 - weight) + channel(overlay) * weight + 50) / 100) << shift
        })
        .sum()
}

fn fill(dc: HDC, rect: &RECT, color: COLORREF) {
    let brush = unsafe { CreateSolidBrush(color) };
    if !brush.is_null() {
        unsafe {
            FillRect(dc, rect, brush);
            DeleteObject(brush);
        }
    }
}

fn rounded(dc: HDC, rect: &RECT, color: COLORREF, line: COLORREF, radius: i32, thickness: i32) {
    let brush = GdiObject::checked(unsafe { CreateSolidBrush(color) });
    let pen = GdiObject::checked(unsafe { CreatePen(PS_SOLID, thickness, line) });
    if let (Ok(brush), Ok(pen)) = (brush, pen) {
        unsafe {
            let old_brush = SelectObject(dc, brush.0);
            let old_pen = SelectObject(dc, pen.0);
            RoundRect(
                dc,
                rect.left + 1,
                rect.top + 1,
                rect.right - 1,
                rect.bottom - 1,
                radius,
                radius,
            );
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
        }
    }
}

fn draw_icon(dc: HDC, icon: &tiny_skia::Pixmap, x: i32, y: i32, ink: COLORREF, bg: COLORREF) {
    let pixels: Vec<_> = icon
        .pixels()
        .iter()
        .map(|pixel| {
            let alpha = u32::from(pixel.alpha());
            let channel = |shift: u32| {
                ((((ink >> shift) & 255u32) * alpha + ((bg >> shift) & 255u32) * (255 - alpha))
                    / 255) as u8
            };
            [channel(16), channel(8), channel(0), 0]
        })
        .collect();
    let width = icon.width() as i32;
    let height = icon.height() as i32;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        StretchDIBits(
            dc,
            x,
            y,
            width,
            height,
            0,
            0,
            width,
            height,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
}
