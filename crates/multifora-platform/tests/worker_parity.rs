use multifora_platform::filesystem::ScratchDir;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use multifora_core::{
    files::OperationFile,
    operations::{Outcome, RenameRequest},
};
use multifora_platform::{
    metadata::read_file_item,
    paths::normalized_path_key,
    worker::{
        run_rename, run_rename_undo, start_rename, start_scan, Cancellation, OperationEvent,
        ScanEvent, ScanRequest,
    },
};

fn file(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, name).unwrap();
    path
}

// Проверяет порядок сканирования и ограничение размера пакетов результатов.
#[test]
fn scans_in_order_in_bounded_batches() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let paths = (0..600)
        .map(|i| file(dir.path(), &format!("{i}.pdf")))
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

// Проверяет порядок смешанного ввода, фильтрацию и дубликаты при сканировании каталогов.
#[test]
fn folder_scan_keeps_mixed_order_filters_and_duplicates() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let first = file(dir.path(), "first.pdf");
    let last = file(dir.path(), "last.docx");
    let folder = dir.path().join("folder");
    let sub = folder.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let inside = file(&folder, "inside.png");
    let ignored = file(&folder, "ignored.xyz");
    let explicit = file(dir.path(), "README");
    let nested = file(&sub, "nested.pdf");
    for (include_directories, expected, duplicates) in [
        (false, vec![&first, &inside, &nested, &explicit], 2),
        (
            true,
            vec![&first, &folder, &inside, &sub, &nested, &explicit],
            3,
        ),
    ] {
        let worker = start_scan(
            ScanRequest::Import {
                paths: vec![
                    first.clone(),
                    folder.clone(),
                    last.clone(),
                    inside.clone(),
                    sub.clone(),
                    explicit.clone(),
                ],
                existing: HashSet::from([normalized_path_key(&last).unwrap()]),
                allow_directories: include_directories,
                expand_directories: true,
            },
            2,
        )
        .unwrap();
        let mut collected = Vec::new();
        loop {
            match worker.events.recv_timeout(Duration::from_secs(10)).unwrap() {
                ScanEvent::Batch(batch) => {
                    collected.extend(batch.into_iter().map(|item| item.path))
                }
                ScanEvent::Finished(report) => {
                    assert_eq!(report.unsupported_paths, vec![ignored.clone()]);
                    assert_eq!(report.duplicates, duplicates);
                    break;
                }
            }
        }
        worker.join().unwrap();
        assert_eq!(collected.iter().collect::<Vec<_>>(), expected);
    }
}

// Проверяет завершение отменённого фонового сканирования при заполненном буфере.
#[test]
fn cancelled_scan_can_join_without_draining_a_full_buffer() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let path = file(dir.path(), "item.pdf");
    let worker = start_scan(ScanRequest::Paths(vec![path; 1000]), 1).unwrap();
    worker.events.recv_timeout(Duration::from_secs(10)).unwrap();
    worker.join().unwrap();
}

// Проверяет передачу новых путей и прогресса фонового переименования.
#[test]
fn background_rename_produces_updated_paths_and_progress() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let first = file(dir.path(), "first.pdf");
    let second = file(dir.path(), "second.pdf");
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
    let mut undo = None;
    loop {
        match worker.events.recv_timeout(Duration::from_secs(10)).unwrap() {
            OperationEvent::Progress(value) => progress.push(value),
            OperationEvent::RenameRecorded(record) => undo = Some(record),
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
    assert_eq!(fs::read_to_string(&first).unwrap(), "second.pdf");
    assert_eq!(fs::read_to_string(&second).unwrap(), "first.pdf");

    let mut undo = undo.unwrap();
    let result = run_rename_undo(&undo, &Cancellation::default(), |_| {});
    assert_eq!(result.outcome(), Outcome::Success);
    undo.apply_result(&result);
    assert!(undo.is_empty());
    assert_eq!(fs::read_to_string(first).unwrap(), "first.pdf");
    assert_eq!(fs::read_to_string(second).unwrap(), "second.pdf");
}

// Проверяет отказ при отмене переименования, если имя занято или объект был заменён.
#[test]
fn rename_undo_rejects_occupied_names_and_replaced_objects() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let original = dir.path().join("original");
    fs::create_dir(&original).unwrap();
    file(&original, "content");
    let current = dir.path().join("renamed");
    let held = dir.path().join("held");
    let item = OperationFile::from(&read_file_item(&original, true).unwrap());
    let request = RenameRequest {
        pairs: vec![(original.clone(), "renamed".into())],
    };
    let cancel = Cancellation::default();
    let mut undo = None;
    let result = run_rename(&request, &[item], &cancel, |event| {
        if let OperationEvent::RenameRecorded(record) = event {
            undo = Some(record);
        }
    });
    assert_eq!(result.outcome(), Outcome::Success);
    let mut undo = undo.unwrap();

    fs::write(&original, "occupied").unwrap();
    let result = run_rename_undo(&undo, &cancel, |_| {});
    assert_eq!(result.outcome(), Outcome::Failed);
    undo.apply_result(&result);
    assert!(!undo.is_empty());
    assert_eq!(fs::read_to_string(&original).unwrap(), "occupied");
    fs::remove_file(&original).unwrap();

    fs::rename(&current, &held).unwrap();
    fs::create_dir(&current).unwrap();
    let result = run_rename_undo(&undo, &cancel, |_| {});
    assert_eq!(result.outcome(), Outcome::Failed);
    assert!(!original.exists());
    fs::remove_dir(&current).unwrap();
    fs::rename(held, &current).unwrap();

    let result = run_rename_undo(&undo, &cancel, |_| {});
    assert_eq!(result.outcome(), Outcome::Success);
    undo.apply_result(&result);
    assert!(undo.is_empty());
    assert_eq!(
        fs::read_to_string(original.join("content")).unwrap(),
        "content"
    );
}

// Проверяет порядок перемещения каталога и вложенного объекта и прогресс всей операции.
#[test]
fn rename_undo_restores_a_folder_and_its_renamed_child() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    let child = file(&folder, "child");
    let files =
        [&folder, &child].map(|path| OperationFile::from(&read_file_item(path, true).unwrap()));
    let request = RenameRequest {
        pairs: vec![
            (folder, "new-folder".into()),
            (child.clone(), "new-child".into()),
        ],
    };
    let cancel = Cancellation::default();
    let mut undo = None;
    let mut progress = Vec::new();
    let result = run_rename(&request, &files, &cancel, |event| match event {
        OperationEvent::RenameRecorded(record) => undo = Some(record),
        OperationEvent::Progress(value) => progress.push(value),
        _ => {}
    });
    assert_eq!(result.outcome(), Outcome::Success);
    assert_eq!(progress, [50, 100]);
    assert_eq!(result.updated_files[0].0.path, child);
    assert!(dir.path().join("new-folder").join("new-child").is_file());

    let mut undo = undo.unwrap();
    progress.clear();
    let result = run_rename_undo(&undo, &cancel, |event| {
        if let OperationEvent::Progress(value) = event {
            progress.push(value);
        }
    });
    assert_eq!(result.outcome(), Outcome::Success, "{:?}", result.errors);
    assert_eq!(progress, [50, 100]);
    assert_eq!(result.updated_files[0].1, dir.path().join("folder"));
    undo.apply_result(&result);
    assert!(undo.is_empty());
    assert_eq!(fs::read_to_string(child).unwrap(), "child");
}
