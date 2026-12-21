//! Снимки состояния файлов, местные даты, заголовки изображений и EXIF для масок.

use std::{
    collections::{BTreeSet, VecDeque},
    fs::{self, File, Metadata as FsMetadata},
    io::{self, BufReader},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use exif::{Context, In, Reader, Tag, Value};
use jiff::{civil::DateTime, tz::TimeZone, Timestamp};
use multifora_core::{
    files::FileItem,
    formats::FileType,
    merge::FileStamp,
    templates::{Metadata, MetadataField},
};

pub fn read_file_item(path: &Path, allow_directories: bool) -> io::Result<FileItem> {
    let info = fs::metadata(path)?;
    if !info.is_file() && !(allow_directories && info.is_dir()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Путь не указывает на файл или папку",
        ));
    }
    Ok(FileItem::from_parts(
        path.to_owned(),
        info.is_file(),
        info.len(),
    ))
}

pub fn refresh_file_item(item: &mut FileItem) -> io::Result<bool> {
    match read_file_item(&item.path, true) {
        Ok(updated) => {
            *item = updated;
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn unix_ns(time: SystemTime) -> i128 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos() as i128,
        Err(error) => -(error.duration().as_nanos() as i128),
    }
}

fn local_date_from_unix_ns(ns: i128) -> Option<String> {
    let timestamp = Timestamp::from_nanosecond(ns).ok()?;
    Some(
        timestamp
            .to_zoned_datetime(TimeZone::system())
            .date()
            .strftime("%Y-%m-%d")
            .to_string(),
    )
}

fn local_date(time: SystemTime) -> Option<String> {
    local_date_from_unix_ns(unix_ns(time))
}

#[cfg(windows)]
fn open_metadata(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().access_mode(0).open(path)
}

#[cfg(windows)]
fn file_identity(file: &File) -> io::Result<(u64, u128)> {
    use std::{ffi::c_void, mem::MaybeUninit, os::windows::io::AsRawHandle};
    #[repr(C)]
    struct FileIdInfo {
        volume: u64,
        id: [u8; 16],
    }
    #[repr(C)]
    struct FileInformation {
        attributes: u32,
        creation: [u32; 2],
        accessed: [u32; 2],
        modified: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            info: *mut c_void,
            length: u32,
        ) -> i32;
        fn GetFileInformationByHandle(handle: *mut c_void, info: *mut FileInformation) -> i32;
    }
    let handle = file.as_raw_handle();
    let mut info = MaybeUninit::<FileIdInfo>::uninit();
    // SAFETY: открытый дескриптор и буфер нужного размера подходят для FileIdInfo (18).
    // Буфер читается только при успехе вызова.
    if unsafe {
        GetFileInformationByHandleEx(
            handle,
            18,
            info.as_mut_ptr().cast(),
            std::mem::size_of::<FileIdInfo>() as u32,
        )
    } != 0
    {
        let info = unsafe { info.assume_init() };
        return Ok((info.volume, u128::from_le_bytes(info.id)));
    }
    let mut info = MaybeUninit::<FileInformation>::uninit();
    // SAFETY: для томов без FILE_ID_INFO используем буфер, инициализируемый при успехе.
    if unsafe { GetFileInformationByHandle(handle, info.as_mut_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let info = unsafe { info.assume_init() };
    Ok((
        u64::from(info.volume),
        (u128::from(info.index_high) << 32) | u128::from(info.index_low),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathIdentity(u64, u128);

#[cfg(windows)]
pub(super) fn identity_for_handle(file: &File) -> io::Result<PathIdentity> {
    let (volume, id) = file_identity(file)?;
    Ok(PathIdentity(volume, id))
}

/// Идентификатор самой записи, включая папки и ссылки.
pub fn path_identity(path: &Path) -> io::Result<PathIdentity> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        let file = fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        identity_for_handle(&file)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let info = fs::symlink_metadata(path)?;
        Ok(PathIdentity(info.dev(), u128::from(info.ino())))
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = path;
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Фиксирует состояние файла для проверки перед обработкой или публикацией.
pub fn file_stamp(path: &Path) -> io::Result<FileStamp> {
    #[cfg(windows)]
    let (info, device, inode) = {
        let file = open_metadata(path)?;
        let info = file.metadata()?;
        let (device, inode) = file_identity(&file)?;
        (info, device, inode)
    };
    #[cfg(unix)]
    let (info, device, inode) = {
        use std::os::unix::fs::MetadataExt;
        let info = fs::metadata(path)?;
        let (device, inode) = (info.dev(), u128::from(info.ino()));
        (info, device, inode)
    };
    #[cfg(not(any(windows, unix)))]
    let (info, device, inode) = (fs::metadata(path)?, 0, 0);
    if !info.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Путь не указывает на файл",
        ));
    }
    Ok(FileStamp {
        device,
        inode,
        size: info.len(),
        modified_ns: unix_ns(info.modified()?),
    })
}

fn created_date(info: &FsMetadata) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let nanos = u32::try_from(info.ctime_nsec()).ok()?;
        let ns = i128::from(info.ctime()) * 1_000_000_000 + i128::from(nanos);
        local_date_from_unix_ns(ns)
    }
    #[cfg(not(unix))]
    {
        local_date(info.created().ok()?)
    }
}

fn parent_name(path: &Path) -> String {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if normalized.file_name().is_some_and(|name| name != "..") => {
                normalized.pop();
            }
            Component::ParentDir if normalized.has_root() => {}
            _ => normalized.push(component.as_os_str()),
        }
    }
    normalized
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn exif_date(path: &Path) -> Option<String> {
    let mut reader = BufReader::new(File::open(path).ok()?);
    let exif = Reader::new().read_from_container(&mut reader).ok()?;
    let field = [
        Tag::DateTimeOriginal,
        Tag::DateTimeDigitized,
        Tag(Context::Tiff, 36867),
        Tag::DateTime,
    ]
    .into_iter()
    .find_map(|tag| exif.get_field(tag, In::PRIMARY))?;
    let Value::Ascii(values) = &field.value else {
        return None;
    };
    let date = std::str::from_utf8(values.first()?)
        .ok()?
        .trim_matches('\0');
    let bytes = date.as_bytes();
    if bytes.len() != 19
        || ![4, 7, 13, 16].into_iter().all(|i| bytes[i] == b':')
        || bytes[10] != b' '
        || bytes
            .iter()
            .enumerate()
            .any(|(i, byte)| !matches!(i, 4 | 7 | 10 | 13 | 16) && !byte.is_ascii_digit())
    {
        return None;
    }
    let iso = format!(
        "{}-{}-{}T{}",
        &date[..4],
        &date[5..7],
        &date[8..10],
        &date[11..]
    );
    iso.parse::<DateTime>()
        .ok()
        .map(|value| value.date().to_string())
}

/// Читает размеры из заголовка без выделения памяти под пиксели.
fn image_metadata(path: &Path) -> Metadata {
    let mut values = Metadata::new();
    let Ok(size) = imagesize::size(path) else {
        return values;
    };
    // Предел числа пикселей совпадает с прежними версиями Multifora.
    if size.width == 0 || size.height == 0 || size.width.saturating_mul(size.height) > 178_956_970 {
        return values;
    }
    values.insert(MetadataField::Width, size.width.to_string());
    values.insert(MetadataField::Height, size.height.to_string());
    if let Some(date) = exif_date(path) {
        values.insert(MetadataField::ExifDate, date);
    }
    values
}

#[derive(Debug, Default)]
pub struct RenameMetadataCache {
    images: VecDeque<(PathBuf, FileStamp, Metadata)>,
}

impl RenameMetadataCache {
    fn image_values(&mut self, path: &Path) -> Metadata {
        let Ok(revision) = file_stamp(path) else {
            return Metadata::new();
        };
        if let Some(index) = self
            .images
            .iter()
            .position(|(stored, stamp, _)| stored == path && *stamp == revision)
        {
            let item = self.images.remove(index).expect("cache index");
            let values = item.2.clone();
            self.images.push_front(item);
            return values;
        }
        let values = image_metadata(path);
        if file_stamp(path).is_ok_and(|stamp| stamp == revision) {
            self.images
                .push_front((path.to_owned(), revision, values.clone()));
            self.images.truncate(256);
        }
        values
    }

    pub fn read(
        &mut self,
        path: &Path,
        fields: &BTreeSet<MetadataField>,
        is_file: bool,
    ) -> Metadata {
        use MetadataField::*;
        let mut values = Metadata::new();
        if fields.contains(&Parent) {
            values.insert(Parent, parent_name(path));
        }
        if fields.iter().all(|field| *field == Parent) {
            return values;
        }
        let Ok(info) = fs::metadata(path) else {
            return values;
        };
        if is_file && fields.contains(&Size) {
            values.insert(Size, info.len().to_string());
        }
        if fields.contains(&Modified) || fields.contains(&FileDate) {
            if let Some(date) = info.modified().ok().and_then(local_date) {
                values.insert(Modified, date.clone());
                values.insert(FileDate, date);
            }
        }
        if fields.contains(&Created) {
            if let Some(date) = created_date(&info) {
                values.insert(Created, date);
            }
        }
        if is_file
            && fields.iter().any(|field| field.is_image())
            && FileType::from_path(path, true) == FileType::Image
        {
            values.extend(self.image_values(path));
        }
        values
    }
}
