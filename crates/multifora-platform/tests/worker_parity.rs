use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use multifora_core::{
    files::OperationFile,
    operations::{Outcome, RenameRequest},
};
use multifora_platform::{
    metadata::read_file_item,
    paths::normalized_path_key,
    worker::{start_rename, start_scan, OperationEvent, ScanEvent, ScanRequest},
};

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "multifora-worker-{}-{}",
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

fn file(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, name).unwrap();
    path
}

#[test]
fn scans_in_order_in_bounded_batches() {
    let dir = TestDir::new();
    let paths = (0..600)
        .map(|i| file(&dir.0, &format!("{i}.pdf")))
        .collect::<Vec<_>>();
    let worker = start_scan(ScanRequest::Paths(paths.clone()), 128).unwrap();
    let mut collected = Vec::new();
    let mut sizes = Vec::new();
    loop {
        match worker.events.recv_timeout(Duration::from_secs(10)).unwrap() {
            ScanEvent::Batch(batch) => {
                sizes.push(batch.len());
                collected.extend(batch.into_iter().map(|item| item.path));
            }
            ScanEvent::Finished(report) => {
                assert!(report.errors.is_empty());
                assert!(!report.cancelled);
                break;
            }
        }
    }
    worker.join().unwrap();
    assert_eq!(collected, paths);
    assert_eq!(sizes, vec![128, 128, 128, 128, 88]);
}

#[test]
fn folder_scan_keeps_mixed_order_filters_and_duplicates() {
    let dir = TestDir::new();
    let first = file(&dir.0, "first.pdf");
    let last = file(&dir.0, "last.docx");
    let folder = dir.0.join("folder");
    let sub = folder.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let inside = file(&folder, "inside.png");
    let ignored = file(&folder, "ignored.xyz");
    let nested = file(&sub, "nested.pdf");
    let worker = start_scan(
        ScanRequest::Contents {
            entries: vec![
                (first.clone(), false),
                (folder, true),
                (last.clone(), false),
                (inside.clone(), false),
            ],
            existing: HashSet::from([normalized_path_key(&last).unwrap()]),
        },
        2,
    )
    .unwrap();
    let mut collected = Vec::new();
    loop {
        match worker.events.recv_timeout(Duration::from_secs(10)).unwrap() {
            ScanEvent::Batch(batch) => collected.extend(batch.into_iter().map(|item| item.path)),
            ScanEvent::Finished(report) => {
                assert_eq!(report.unsupported_paths, vec![ignored]);
                assert_eq!(report.duplicates, 2);
                break;
            }
        }
    }
    worker.join().unwrap();
    assert_eq!(collected, vec![first, inside, nested]);
}

#[test]
fn cancelled_scan_can_join_without_draining_a_full_buffer() {
    let dir = TestDir::new();
    let path = file(&dir.0, "item.pdf");
    let worker = start_scan(ScanRequest::Paths(vec![path; 1000]), 1).unwrap();
    worker.events.recv_timeout(Duration::from_secs(10)).unwrap();
    worker.join().unwrap();
}

#[test]
fn background_rename_produces_updated_paths_and_progress() {
    let dir = TestDir::new();
    let first = file(&dir.0, "first.pdf");
    let second = file(&dir.0, "second.pdf");
    let files = [&first, &second]
        .into_iter()
        .map(|path| OperationFile::from(&read_file_item(path, true).unwrap()))
        .collect();
    let request = RenameRequest {
        pairs: vec![
            (first.clone(), "second.pdf".into()),
            (second.clone(), "first.pdf".into()),
        ],
    };
    let worker = start_rename(request, files).unwrap();
    let mut progress = Vec::new();
    loop {
        match worker.events.recv_timeout(Duration::from_secs(10)).unwrap() {
            OperationEvent::Progress(value) => progress.push(value),
            OperationEvent::Finished(result) => {
                assert_eq!(result.outcome(), Outcome::Success);
                assert_eq!(result.updated_files.len(), 2);
                break;
            }
            _ => {}
        }
    }
    worker.join().unwrap();
    assert_eq!(progress, vec![50, 100]);
    assert_eq!(fs::read_to_string(first).unwrap(), "second.pdf");
    assert_eq!(fs::read_to_string(second).unwrap(), "first.pdf");
}
