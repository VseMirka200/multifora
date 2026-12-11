use super::native::{send, set_text};
use multifora::craft::PagePreview;
use std::io;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::time::SystemTime;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{IMAGE_BITMAP, STM_SETIMAGE};

pub(super) struct Preview {
    pub files: Vec<PathBuf>,
    pub document: usize,
    pub page: usize,
    pub pages: Option<usize>,
    revisions: Vec<(u64, SystemTime)>,
    bitmap: HBITMAP,
}

impl Preview {
    pub fn new(files: Vec<PathBuf>) -> io::Result<Self> {
        let revisions = revisions(&files)?;
        Ok(Self {
            files,
            revisions,
            document: 0,
            page: 0,
            pages: None,
            bitmap: null_mut(),
        })
    }

    pub fn check(&self, files: &[PathBuf]) -> io::Result<()> {
        if self.files != files || self.revisions != revisions(files)? {
            return Err(io::Error::other(
                "Документы изменились после предпросмотра. Откройте предпросмотр заново",
            ));
        }
        Ok(())
    }

    pub fn display(&mut self, picture: HWND, caption: HWND, frame: PagePreview) -> io::Result<()> {
        let (width, height) = frame.image.dimensions();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = unsafe {
            CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0)
        };
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                unsafe { DeleteObject(bitmap) };
            }
            return Err(io::Error::last_os_error());
        }
        let output = unsafe {
            std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (width * height) as usize)
        };
        for (pixel, rgb) in output.iter_mut().zip(frame.image.pixels()) {
            *pixel = [rgb[2], rgb[1], rgb[0], 0];
        }
        self.clear_image(picture);
        send(
            picture,
            STM_SETIMAGE,
            IMAGE_BITMAP as WPARAM,
            bitmap as LPARAM,
        );
        self.bitmap = bitmap;
        self.pages = Some(frame.pages);
        set_text(
            caption,
            &format!(
                "Документ {} из {} · страница {} из {}",
                self.document + 1,
                self.files.len(),
                self.page + 1,
                frame.pages
            ),
        );
        Ok(())
    }

    pub fn clear_image(&mut self, picture: HWND) {
        if !self.bitmap.is_null() {
            let displayed = send(picture, STM_SETIMAGE, IMAGE_BITMAP as WPARAM, 0) as HBITMAP;
            unsafe {
                if !displayed.is_null() && displayed != self.bitmap {
                    DeleteObject(displayed);
                }
                DeleteObject(self.bitmap);
            }
            self.bitmap = null_mut();
        }
    }
}

fn revisions(files: &[PathBuf]) -> io::Result<Vec<(u64, SystemTime)>> {
    files
        .iter()
        .map(|path| {
            let metadata = std::fs::metadata(path)?;
            Ok((metadata.len(), metadata.modified()?))
        })
        .collect()
}

impl Drop for Preview {
    fn drop(&mut self) {
        if !self.bitmap.is_null() {
            unsafe { DeleteObject(self.bitmap) };
        }
    }
}
