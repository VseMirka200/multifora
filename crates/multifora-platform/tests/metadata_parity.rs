use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use multifora_core::{formats::FileType, templates::MetadataField::*};
use multifora_platform::metadata::{
    file_stamp, read_file_item, refresh_file_item, RenameMetadataCache,
};

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "multifora-meta-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("{error}"),
            }
        }
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reads_file_snapshot_and_stamp() {
    let dir = TestDir::new();
    let path = dir.0.join("Документ.PDF");
    fs::write(&path, b"first").unwrap();
    let mut item = read_file_item(&path, true).unwrap();
    assert_eq!(item.size, 5);
    assert_eq!(item.file_type, FileType::Document);
    let first = file_stamp(&path).unwrap();
    assert_eq!(first.size, 5);
    assert_eq!(file_stamp(&path).unwrap(), first);
    fs::write(&path, b"second larger").unwrap();
    assert!(refresh_file_item(&mut item).unwrap());
    assert_eq!(item.size, 13);
    assert_ne!(file_stamp(&path).unwrap(), first);
    assert!(file_stamp(&dir.0).is_err());
    let folder = read_file_item(&dir.0, true).unwrap();
    assert_eq!(folder.file_type, FileType::Folder);
    assert!(read_file_item(&dir.0, false).is_err());
    fs::remove_file(&path).unwrap();
    assert!(!refresh_file_item(&mut item).unwrap());
}

#[test]
fn actual_image_headers_exif_and_revision_cache() {
    let dir = TestDir::new();
    let path = dir.0.join("photo.jpg");
    fs::write(&path, include_bytes!("fixtures/photo.jpg")).unwrap();
    let mut cache = RenameMetadataCache::default();
    let fields = BTreeSet::from([Parent, Size, Created, Modified, Width, Height, ExifDate]);
    let first = cache.read(&path, &fields, true);
    assert_eq!(first[&Width], "16");
    assert_eq!(first[&Height], "9");
    assert_eq!(first[&ExifDate], "2024-02-03");
    assert_eq!(first[&Size], fs::metadata(&path).unwrap().len().to_string());
    assert_eq!(first[&Modified], first[&FileDate]);
    assert_eq!(first[&Created].len(), 10);
    assert_eq!(cache.read(&path, &fields, true), first);
    fs::write(&path, include_bytes!("fixtures/other.png")).unwrap();
    let second = cache.read(&path, &fields, true);
    assert_eq!(second[&Width], "16");
    assert_eq!(second[&Height], "9");
    assert!(!second.contains_key(&ExifDate));
    fs::write(&path, b"corrupt").unwrap();
    let invalid = cache.read(&path, &fields, true);
    assert!(!invalid.contains_key(&Width));
    assert!(!invalid.contains_key(&Height));
}

#[test]
fn missing_and_folder_metadata_remain_best_effort() {
    let dir = TestDir::new();
    let folder = dir.0.join("Archive");
    fs::create_dir(&folder).unwrap();
    let mut cache = RenameMetadataCache::default();
    let fields = BTreeSet::from([Parent, Size, Width, Height, ExifDate]);
    let missing = cache.read(&folder.join("missing.jpg"), &fields, true);
    assert_eq!(missing[&Parent], "Archive");
    assert_eq!(missing.len(), 1);
    let values = cache.read(&folder, &fields, false);
    assert_eq!(values.len(), 1);
    assert_eq!(
        cache.read(Path::new("name.txt"), &BTreeSet::from([Parent]), true)[&Parent],
        ""
    );
}

#[test]
fn image_fixtures_preserve_dimensions_and_capture_dates() {
    let dir = TestDir::new();
    let mut cache = RenameMetadataCache::default();
    let fields = BTreeSet::from([Width, Height, ExifDate]);
    for (name, bytes, has_exif) in [
        (
            "metadata.gif",
            include_bytes!("fixtures/metadata.gif").as_slice(),
            false,
        ),
        (
            "metadata.webp",
            include_bytes!("fixtures/metadata.webp").as_slice(),
            true,
        ),
        (
            "metadata.bmp",
            include_bytes!("fixtures/metadata.bmp").as_slice(),
            false,
        ),
        (
            "metadata.png",
            include_bytes!("fixtures/metadata.png").as_slice(),
            true,
        ),
    ] {
        let path = dir.0.join(name);
        fs::write(&path, bytes).unwrap();
        let metadata = cache.read(&path, &fields, true);
        assert_eq!(metadata[&Width], "16", "{name}");
        assert_eq!(metadata[&Height], "9", "{name}");
        assert_eq!(
            metadata.get(&ExifDate).map(String::as_str),
            has_exif.then_some("2024-02-03"),
            "{name}"
        );
    }
}
