use super::appearance;
use super::jobs::{self, Thumbnail, ThumbnailLoad};
use super::native::{create, send, set_text, wide};
use multifora::craft::{FileRevision, file_revision};
use std::io;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::mpsc::TryRecvError;
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, DIB_RGB_COLORS, DeleteObject,
    InvalidateRect, SRCCOPY, StretchDIBits,
};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const THUMB_WIDTH: i32 = 72;
const THUMB_HEIGHT: i32 = 88;
type PageOrder = Vec<(usize, usize)>;

pub(super) struct Grid {
    pub window: HWND,
    pub caption: HWND,
    images: HIMAGELIST,
    files: Vec<PathBuf>,
    revisions: Vec<FileRevision>,
    pages: Vec<Page>,
    loader: Option<ThumbnailLoad>,
    stopped: Vec<JoinHandle<()>>,
    failed: bool,
    drag: Option<usize>,
}

struct Page {
    document: usize,
    number: usize,
    width: i32,
    height: i32,
    pixels: Vec<[u8; 4]>,
}

impl Grid {
    pub fn new(parent: HWND, id: u16) -> io::Result<Self> {
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES,
        };
        if unsafe { InitCommonControlsEx(&classes) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let caption = create(parent, 0, "STATIC", "", 0)?;
        let window = create(
            parent,
            id,
            "SysListView32",
            "",
            WS_TABSTOP
                | WS_BORDER
                | LVS_ICON
                | LVS_AUTOARRANGE
                | LVS_SHOWSELALWAYS
                | LVS_SHAREIMAGELISTS,
        )?;
        let images = unsafe { ImageList_Create(THUMB_WIDTH, THUMB_HEIGHT, ILC_COLOR32, 1, 1) };
        if images == 0 {
            return Err(io::Error::last_os_error());
        }
        // Общий значок задаёт область выбора стандартному списку. Изображения рисуются внутри карточек.
        let placeholder = unsafe { CreateBitmap(THUMB_WIDTH, THUMB_HEIGHT, 1, 32, null()) };
        let icon = unsafe { ImageList_Add(images, placeholder, null_mut()) };
        unsafe { DeleteObject(placeholder) };
        if icon < 0 {
            unsafe { ImageList_Destroy(images) };
            return Err(io::Error::other("Не удалось создать ячейку миниатюры"));
        }
        send(
            window,
            LVM_SETIMAGELIST,
            LVSIL_NORMAL as usize,
            images as LPARAM,
        );
        send(
            window,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as LPARAM,
        );
        let grid = Self {
            window,
            caption,
            images,
            files: Vec::new(),
            revisions: Vec::new(),
            pages: Vec::new(),
            loader: None,
            stopped: Vec::new(),
            failed: false,
            drag: None,
        };
        grid.show(false);
        Ok(grid)
    }

    pub fn show(&self, visible: bool) {
        let command = if visible { SW_SHOW } else { SW_HIDE };
        unsafe {
            ShowWindow(self.window, command);
            ShowWindow(self.caption, command);
        }
    }

    pub fn resize(&self, style: &appearance::Style, width: i32) {
        let columns = (width / style.px(220)).clamp(1, 3);
        let spacing = ((width - style.px(25)) / columns).max(style.px(110));
        let height = style.px(106).max(THUMB_HEIGHT + 12);
        send(
            self.window,
            LVM_SETICONSPACING,
            0,
            (spacing | height << 16) as LPARAM,
        );
    }

    pub fn loading(&self) -> bool {
        self.loader.is_some()
    }

    pub fn cancel(&mut self) {
        self.stop_loader();
        self.pages.clear();
        self.failed = true;
        send(self.window, LVM_DELETEALLITEMS, 0, 0);
        self.update_caption();
    }

    pub fn can_merge(&self, documents: usize) -> bool {
        if self.loading() {
            return false;
        }
        let selected = send(self.window, LVM_GETSELECTEDCOUNT, 0, 0);
        if selected != 0 {
            selected >= 2
        } else {
            documents >= 2 || self.pages.len() >= 2
        }
    }

    pub fn clear(&mut self) {
        self.stop_loader();
        self.files.clear();
        self.revisions.clear();
        self.pages.clear();
        self.failed = false;
        self.drag = None;
        send(self.window, LVM_DELETEALLITEMS, 0, 0);
        self.update_caption();
    }

    pub fn load(&mut self, files: Vec<PathBuf>, reload: bool) -> io::Result<()> {
        if files == self.files && !reload {
            return Ok(());
        }
        self.clear();
        self.files = files;
        if !self.files.is_empty() {
            let result = (|| {
                self.revisions = revisions(&self.files)?;
                self.loader = Some(jobs::load_thumbnails(self.files.clone())?);
                Ok(())
            })();
            if let Err(error) = result {
                self.failed = true;
                self.update_caption();
                return Err(error);
            }
        }
        self.update_caption();
        Ok(())
    }

    pub fn poll(&mut self) -> io::Result<()> {
        self.stopped.retain(|worker| !worker.is_finished());
        let Some(loader) = &self.loader else {
            return Ok(());
        };
        let mut batch = Vec::new();
        let mut result = Ok(());
        let mut finished = false;
        for _ in 0..24 {
            match loader.receiver.try_recv() {
                Ok(Ok(thumbnail)) => batch.push(thumbnail),
                Ok(Err(error)) => {
                    result = Err(error);
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        if batch.is_empty() && !finished && result.is_ok() {
            return Ok(());
        }
        result = result.and_then(|()| {
            for thumbnail in batch {
                self.append(thumbnail)?;
            }
            Ok(())
        });
        if finished || result.is_err() {
            if result.is_err() {
                self.cancel();
                return result;
            }
            self.stop_loader();
        }
        self.update_caption();
        result
    }

    fn stop_loader(&mut self) {
        if let Some(loader) = self.loader.take() {
            self.stopped.push(loader.stop());
        }
    }

    fn append(&mut self, thumbnail: Thumbnail) -> io::Result<()> {
        self.pages.push(Page {
            document: thumbnail.document,
            number: thumbnail.page,
            width: thumbnail.image.width() as i32,
            height: thumbnail.image.height() as i32,
            pixels: thumbnail
                .image
                .pixels()
                .map(|rgb| [rgb[2], rgb[1], rgb[0], 0])
                .collect(),
        });
        self.write_item(self.pages.len() - 1, LVM_INSERTITEMW)
    }

    fn write_item(&self, index: usize, command: u32) -> io::Result<()> {
        let page = &self.pages[index];
        let name = self.files[page.document]
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let mut label = wide(format!(
            "{}. {}\nСтраница {}",
            index + 1,
            name,
            page.number + 1
        ));
        let item = LVITEMW {
            mask: LVIF_TEXT | LVIF_IMAGE,
            iItem: index as i32,
            iImage: 0,
            pszText: label.as_mut_ptr(),
            ..Default::default()
        };
        let result = send(self.window, command, 0, &item as *const LVITEMW as LPARAM);
        if (command == LVM_INSERTITEMW && result == -1) || (command == LVM_SETITEMW && result == 0)
        {
            return Err(io::Error::other("Не удалось обновить карточку страницы"));
        }
        Ok(())
    }

    fn selection(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        let mut next = usize::MAX;
        loop {
            let index = send(self.window, LVM_GETNEXTITEM, next, LVNI_SELECTED as LPARAM);
            if index < 0 {
                return rows;
            }
            next = index as usize;
            rows.push(next);
        }
    }

    fn item_state(&self, index: usize, mask: u32, state: u32) {
        let item = LVITEMW {
            state,
            stateMask: mask,
            ..Default::default()
        };
        send(
            self.window,
            LVM_SETITEMSTATE,
            index,
            &item as *const LVITEMW as LPARAM,
        );
    }

    pub fn select_all(&self) {
        self.item_state(usize::MAX, LVIS_SELECTED, LVIS_SELECTED);
        self.update_caption();
    }

    pub fn update_caption(&self) {
        let label = if self.files.is_empty() {
            "Добавьте документы PDF или DOCX".to_owned()
        } else if self.failed {
            "Предпросмотр недоступен. Целые документы можно объединить".to_owned()
        } else if self.loading() {
            format!("Загрузка страниц… {}", self.pages.len())
        } else {
            let count = send(self.window, LVM_GETSELECTEDCOUNT, 0, 0);
            format!(
                "Страницы результата · всего {} · выбрано {}",
                self.pages.len(),
                count
            )
        };
        if super::native::text(self.caption) != label {
            set_text(self.caption, &label);
        }
        unsafe { InvalidateRect(self.window, null(), 1) };
    }

    pub fn draw(&self, style: &appearance::Style, event: &NMCUSTOMDRAW) -> LRESULT {
        if event.dwDrawStage == CDDS_PREPAINT {
            return CDRF_NOTIFYITEMDRAW as LRESULT;
        }
        if event.dwDrawStage != CDDS_ITEMPREPAINT {
            return CDRF_DODEFAULT as LRESULT;
        }
        let index = event.dwItemSpec;
        let Some(page) = self.pages.get(index) else {
            return CDRF_DODEFAULT as LRESULT;
        };
        let mut position = POINT::default();
        if send(
            self.window,
            LVM_GETITEMPOSITION,
            index,
            &mut position as *mut POINT as LPARAM,
        ) == 0
        {
            return CDRF_DODEFAULT as LRESULT;
        }
        let spacing = send(self.window, LVM_GETITEMSPACING, 0, 0) as u32;
        let width = i32::from(spacing as u16);
        let height = i32::from((spacing >> 16) as u16);
        let left = position.x - (width - THUMB_WIDTH) / 2 + style.px(4);
        let top = position.y + style.px(2);
        let area = RECT {
            left,
            top,
            right: left + width - style.px(8),
            bottom: top + height - style.px(8),
        };
        let image_x = left + style.px(7);
        let image_y = top + (area.bottom - top - style.px(THUMB_HEIGHT)) / 2;
        let name = self.files[page.document]
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let subtitle = format!("{}. Страница {}", index + 1, page.number + 1);
        style.page_card(
            event,
            &area,
            &name,
            &subtitle,
            image_x + style.px(THUMB_WIDTH + 8),
        );
        page.draw(style, event, image_x, image_y);
        CDRF_SKIPDEFAULT as LRESULT
    }

    pub fn move_focused(&mut self, forward: bool) -> io::Result<()> {
        let index = send(
            self.window,
            LVM_GETNEXTITEM,
            usize::MAX,
            LVNI_FOCUSED as LPARAM,
        );
        if let Ok(index) = usize::try_from(index) {
            let target = if forward {
                index.checked_add(1)
            } else {
                index.checked_sub(1)
            };
            if let Some(target) = target {
                self.move_page(index, target)?;
            }
        }
        Ok(())
    }

    pub fn start_drag(&mut self, index: i32) -> bool {
        self.drag = (!self.loading())
            .then(|| usize::try_from(index).ok())
            .flatten();
        self.drag.is_some()
    }

    pub fn end_drag(&mut self, point: Option<POINT>) -> io::Result<bool> {
        let Some(index) = self.drag.take() else {
            return Ok(false);
        };
        if let Some(pt) = point {
            let mut hit = LVHITTESTINFO {
                pt,
                ..Default::default()
            };
            let target = send(
                self.window,
                LVM_HITTEST,
                0,
                &mut hit as *mut LVHITTESTINFO as LPARAM,
            );
            if let Ok(target) = usize::try_from(target) {
                self.move_page(index, target)?;
            }
        }
        Ok(true)
    }

    fn move_page(&mut self, from: usize, to: usize) -> io::Result<()> {
        if self.loading() || from == to || from >= self.pages.len() || to >= self.pages.len() {
            return Ok(());
        }
        let selected = self.selection();
        let page = self.pages.remove(from);
        self.pages.insert(to, page);
        self.item_state(usize::MAX, LVIS_SELECTED | LVIS_FOCUSED, 0);
        for index in from.min(to)..=from.max(to) {
            self.write_item(index, LVM_SETITEMW)?;
        }
        for index in selected {
            let index = if index == from {
                to
            } else if from < index && index <= to {
                index - 1
            } else if to <= index && index < from {
                index + 1
            } else {
                index
            };
            self.item_state(index, LVIS_SELECTED, LVIS_SELECTED);
        }
        self.item_state(to, LVIS_FOCUSED, LVIS_FOCUSED);
        send(self.window, LVM_ENSUREVISIBLE, to, 0);
        self.update_caption();
        Ok(())
    }

    pub fn plan(&self, files: &[PathBuf]) -> io::Result<(PageOrder, Option<Vec<FileRevision>>)> {
        if self.files != files || self.loading() || self.failed {
            return Ok((Vec::new(), None));
        }
        let selected = self.selection();
        let order: PageOrder = if selected.is_empty() {
            self.pages
                .iter()
                .map(|page| (page.document, page.number))
                .collect()
        } else {
            selected
                .into_iter()
                .map(|index| &self.pages[index])
                .map(|page| (page.document, page.number))
                .collect()
        };
        let current = revisions(files)?;
        if self.revisions != current {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Документы изменились. Обновите предпросмотр перед объединением",
            ));
        }
        if files.len() >= 2 && order.len() == self.pages.len() && order.is_sorted() {
            Ok((Vec::new(), Some(current)))
        } else {
            Ok((order, Some(current)))
        }
    }
}

#[cfg(test)]
pub(super) fn check_page_order(grid: &mut Grid) -> io::Result<Vec<PathBuf>> {
    struct Sources {
        directory: PathBuf,
        files: Vec<PathBuf>,
    }
    impl Drop for Sources {
        fn drop(&mut self) {
            for path in &self.files {
                let _ = std::fs::remove_file(path);
            }
            let _ = std::fs::remove_dir(&self.directory);
        }
    }

    let directory = std::env::temp_dir().join(format!(
        "multifora-{}-{}",
        uuid::Uuid::new_v4(),
        "длинный-путь-".repeat(12)
    ));
    std::fs::create_dir(&directory)?;
    let mut sources = Sources {
        directory,
        files: Vec::new(),
    };
    for name in ["Договор.pdf", "Приложение.pdf"] {
        let path = sources.directory.join(name);
        std::fs::File::create_new(&path)?;
        sources.files.push(path);
    }
    grid.clear();
    grid.files.clone_from(&sources.files);
    grid.revisions = revisions(&sources.files)?;
    for (document, page) in [(0, 0), (0, 1), (1, 0)] {
        grid.append(Thumbnail {
            document,
            page,
            image: image::RgbImage::from_pixel(50, 70, image::Rgb([250, 250, 250])),
        })?;
    }
    assert!(grid.plan(&sources.files)?.0.is_empty());
    grid.item_state(
        0,
        LVIS_FOCUSED | LVIS_SELECTED,
        LVIS_FOCUSED | LVIS_SELECTED,
    );
    assert!(!grid.can_merge(2));
    grid.item_state(2, LVIS_SELECTED, LVIS_SELECTED);
    assert_eq!(grid.plan(&sources.files)?.0, [(0, 0), (1, 0)]);
    grid.move_focused(true)?;
    assert_eq!(grid.plan(&sources.files)?.0, [(0, 0), (1, 0)]);
    grid.move_focused(true)?;
    assert_eq!(grid.plan(&sources.files)?.0, [(1, 0), (0, 0)]);
    grid.select_all();
    assert_eq!(grid.plan(&sources.files)?.0, [(0, 1), (1, 0), (0, 0)]);
    let mut target = windows_sys::Win32::Foundation::RECT {
        left: LVIR_ICON as i32,
        ..Default::default()
    };
    assert_ne!(
        send(
            grid.window,
            LVM_GETITEMRECT,
            0,
            &mut target as *mut _ as LPARAM
        ),
        0
    );
    assert!(grid.start_drag(2));
    assert!(grid.end_drag(Some(POINT {
        x: (target.left + target.right) / 2,
        y: (target.top + target.bottom) / 2,
    }))?);
    assert!(grid.plan(&sources.files)?.0.is_empty());
    std::fs::write(&sources.files[0], b"changed")?;
    assert_eq!(
        grid.plan(&sources.files).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    Ok(sources.files.clone())
}

impl Drop for Grid {
    fn drop(&mut self) {
        self.stop_loader();
        for worker in self.stopped.drain(..) {
            let _ = worker.join();
        }
        // Список использует LVS_SHAREIMAGELISTS, поэтому изображениями владеет окно приложения.
        unsafe { ImageList_Destroy(self.images) };
    }
}

fn revisions(files: &[PathBuf]) -> io::Result<Vec<FileRevision>> {
    files.iter().map(|path| file_revision(path)).collect()
}

impl Page {
    fn draw(&self, style: &appearance::Style, event: &NMCUSTOMDRAW, x: i32, y: i32) {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.width,
                biHeight: -self.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            StretchDIBits(
                event.hdc,
                x + style.px((THUMB_WIDTH - self.width) / 2),
                y + style.px((THUMB_HEIGHT - self.height) / 2),
                style.px(self.width),
                style.px(self.height),
                0,
                0,
                self.width,
                self.height,
                self.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}
