use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use multifora_app::{
    controller::{ConfirmedOperation, Controller, FolderMode, PreparedOperation, Resources},
    queue::Page,
    rename_preview::refresh_rename,
};
use multifora_core::{
    files::OperationFile,
    operations::{OperationRequest, Outcome, RenameRequest},
    templates::RenameRule,
};
use multifora_platform::{filesystem::ScratchDir, profile::Profile};

fn controller(dir: &ScratchDir) -> Controller {
    Controller::open(
        Profile::from_home(dir.path().join("profile")),
        Resources {
            root: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
            engine_cache: dir.path().join("cache"),
        },
    )
    .unwrap()
}
fn drain(controller: &mut Controller) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        controller.poll();
        if !controller.busy() {
            break;
        }
        assert!(Instant::now() < deadline, "background task did not finish");
        thread::sleep(Duration::from_millis(5));
    }
}

// Проверяет импорт, сводку очереди и полный цикл переименования реальных файлов.
#[test]
fn import_queue_summary_and_real_rename_lifecycle() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut app = controller(&dir);
    let source = dir.path().join("a.pdf");
    let extra = dir.path().join("a.unknown");
    fs::write(&source, b"original").unwrap();
    fs::write(&extra, b"extra").unwrap();
    app.import(
        vec![
            source.clone(),
            source.clone(),
            extra.clone(),
            dir.path().join("missing"),
        ],
        FolderMode::Folder,
    )
    .unwrap();
    drain(&mut app);
    let summary = app.last_import.unwrap();
    assert_eq!(
        (
            summary.added,
            summary.duplicates,
            summary.unsupported,
            summary.unavailable
        ),
        (2, 1, 0, 1)
    );
    assert_eq!(app.queue.rows()[1].item.path, extra);
    let row = &app.queue.rows()[0];
    let id = row.id;
    let file = OperationFile::from(&row.item);
    app.queue.filter.page = Page::Rename;
    app.start(PreparedOperation {
        request: OperationRequest::Rename(RenameRequest {
            pairs: vec![(source.clone(), "b.pdf".into())],
        }),
        files: vec![file],
        hidden_checked: 0,
    })
    .unwrap();
    drain(&mut app);
    assert_eq!(
        app.last_result.as_ref().unwrap().outcome(),
        Outcome::Success
    );
    assert!(!source.exists());
    assert_eq!(fs::read(dir.path().join("b.pdf")).unwrap(), b"original");
    assert_eq!(app.queue.row(id).unwrap().item.name, "b.pdf");
    assert!(app
        .journal_text()
        .contains("Операция «Переименование»: успешно завершена"));
    assert!(app.status.contains("успешно завершена"));
    assert!(app.status_for_footer().is_empty());
    app.status = "Файл недоступен".into();
    assert_eq!(app.status_for_footer(), "Файл недоступен");

    assert!(app.can_undo_rename());
    let last_result = app.last_result.clone().unwrap();
    let last_request = app.last_request.clone();
    app.undo_rename().unwrap();
    assert!(app.undo_rename().is_err());
    assert_eq!(app.last_result.as_ref(), Some(&last_result));
    assert_eq!(app.last_request, last_request);
    assert!(app.retry().is_err());
    drain(&mut app);
    assert!(!app.can_undo_rename());
    assert_eq!(app.queue.row(id).unwrap().item.path, source);
    assert_eq!(fs::read(&source).unwrap(), b"original");
    assert!(!dir.path().join("b.pdf").exists());
    assert!(app.last_request.is_none());
    assert_ne!(app.last_result.as_ref(), Some(&last_result));
    assert!(app.journal_text().contains("Откат переименования"));
}

#[test]
fn folder_rename_and_undo_keep_imported_descendants_in_the_queue() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let folder = dir.path().join("folder");
    let child = folder.join("sub");
    fs::create_dir_all(&child).unwrap();
    let file = child.join("data.txt");
    fs::write(&file, b"source").unwrap();
    let mut app = controller(&dir);
    app.import(vec![folder.clone()], FolderMode::Tree).unwrap();
    drain(&mut app);
    let parent_id = app.queue.rows()[0].id;
    let child_id = app.queue.rows()[1].id;
    let file_id = app.queue.rows()[2].id;
    app.queue.set_checked(file_id, true);

    app.manual_rename(parent_id, "renamed").unwrap();
    let new_child = dir.path().join("renamed/sub");
    let new_file = new_child.join("data.txt");
    assert_eq!(app.queue.row(child_id).unwrap().item.path, new_child);
    assert_eq!(app.queue.row(file_id).unwrap().item.path, new_file);
    assert!(app.queue.row(file_id).unwrap().checked);
    app.import(vec![new_file], FolderMode::Folder).unwrap();
    drain(&mut app);
    assert_eq!(app.last_import.unwrap().duplicates, 1);
    app.undo_rename().unwrap();
    drain(&mut app);
    assert_eq!(app.queue.row(child_id).unwrap().item.path, child);
    assert_eq!(app.queue.row(file_id).unwrap().item.path, file);
    assert_eq!(fs::read(&file).unwrap(), b"source");

    let files = [parent_id, child_id]
        .into_iter()
        .map(|id| OperationFile::from(&app.queue.row(id).unwrap().item))
        .collect();
    app.start(PreparedOperation {
        request: OperationRequest::Rename(RenameRequest {
            pairs: vec![(folder, "batch".into()), (child.clone(), "nested".into())],
        }),
        files,
        hidden_checked: 0,
    })
    .unwrap();
    drain(&mut app);
    assert_eq!(
        app.last_result.as_ref().unwrap().outcome(),
        Outcome::Success
    );
    let nested = dir.path().join("batch/nested");
    assert_eq!(app.queue.row(child_id).unwrap().item.path, nested);
    assert!(app
        .last_result
        .as_ref()
        .unwrap()
        .updated_files
        .iter()
        .any(|(_, target)| *target == nested));
    assert_eq!(
        app.queue.row(file_id).unwrap().item.path,
        nested.join("data.txt")
    );

    app.undo_rename().unwrap();
    drain(&mut app);
    assert_eq!(
        app.last_result.as_ref().unwrap().outcome(),
        Outcome::Success
    );
    assert_eq!(app.queue.row(child_id).unwrap().item.path, child);
    assert_eq!(app.queue.row(file_id).unwrap().item.path, file);
    assert_eq!(fs::read(file).unwrap(), b"source");
}

#[test]
fn renaming_only_the_selected_folder_updates_separately_added_files() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let folder = dir.path().join("Фото");
    let nested = folder.join("2026");
    let other = dir.path().join("Фотоархив");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir(&other).unwrap();
    let file = nested.join("отчёт.txt");
    let neighbor = other.join("отчёт.txt");
    fs::write(&file, b"inside").unwrap();
    fs::write(&neighbor, b"outside").unwrap();

    let mut app = controller(&dir);
    app.import(
        vec![file.clone(), neighbor.clone(), folder.clone()],
        FolderMode::Folder,
    )
    .unwrap();
    drain(&mut app);
    let [file_id, neighbor_id, folder_id] = std::array::from_fn(|index| app.queue.rows()[index].id);
    app.queue.filter.page = Page::Rename;
    app.queue.set_checked(folder_id, true);
    let data = serde_json::json!({"text": "Архив_", "position": "start"});
    let rule = RenameRule::from_data("Добавить текст", data.as_object().unwrap()).unwrap();
    let preview = refresh_rename(
        &mut app.queue,
        &rule,
        jiff::civil::Date::new(2026, 12, 27).unwrap(),
        &mut Default::default(),
    )
    .unwrap();
    let request = preview.request.unwrap();
    assert_eq!(request.pairs, [(folder, "Архив_Фото".to_owned())]);
    app.start(PreparedOperation {
        request: OperationRequest::Rename(request),
        files: preview.files,
        hidden_checked: preview.hidden_checked,
    })
    .unwrap();
    drain(&mut app);

    let new_parent = dir.path().join("Архив_Фото/2026");
    let new_file = new_parent.join("отчёт.txt");
    let row = app.queue.row(file_id).unwrap();
    assert_eq!(row.item.path, new_file);
    assert_eq!(row.item.folder, new_parent);
    assert_eq!(row.preview.folder, new_parent);
    assert!(!row.checked);
    assert_eq!(app.queue.row(neighbor_id).unwrap().item.path, neighbor);
    assert_eq!(fs::read(new_file).unwrap(), b"inside");
    assert_eq!(fs::read(&neighbor).unwrap(), b"outside");

    app.undo_rename().unwrap();
    drain(&mut app);
    let row = app.queue.row(file_id).unwrap();
    assert_eq!(row.item.path, file);
    assert_eq!(row.preview.folder, nested);
    assert_eq!(fs::read(file).unwrap(), b"inside");
}

// Проверяет защиту повреждённого файла профиля от перезаписи.
#[test]
fn damaged_profile_is_not_overwritten() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = Profile::from_home(dir.path().join("profile"));
    fs::create_dir_all(profile.directory()).unwrap();
    let path = profile.settings_path();
    fs::write(&path, b"{bad").unwrap();
    let mut app = controller(&dir);
    assert!(app.profile_error.is_some());
    assert!(app.save_settings().is_err());
    assert_eq!(fs::read(path).unwrap(), b"{bad");
}

// Проверяет полный цикл чтения старого профиля, записи и повторного запуска.
#[test]
fn legacy_profile_survives_migration_and_reopen() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = Profile::from_home(dir.path().join("profile"));
    let [legacy, ..] = profile.legacy_settings();
    fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    let original = br#"{"release_probe":{"nested":[1,true,"keep"]}}"#;
    fs::write(&legacy, original).unwrap();

    let mut app = controller(&dir);
    assert!(app.profile_error.is_none());
    let backup = profile.directory().join("rust-initial-profile-backup");
    assert!(backup.join("complete").is_file());
    assert_eq!(
        fs::read(backup.join("settings-legacy-python.json")).unwrap(),
        original
    );
    app.save_settings().unwrap();
    drop(app);

    let mut reopened = controller(&dir);
    assert!(reopened.profile_error.is_none());
    reopened.save_settings().unwrap();
    let path = profile.settings_path();
    let saved = multifora_platform::profile::settings_store::read_settings(&path)
        .unwrap()
        .unwrap();
    let expected = serde_json::json!({"nested":[1,true,"keep"]});
    assert_eq!(saved.get("release_probe"), Some(&expected));
    assert_eq!(fs::read(&legacy).unwrap(), original);
    assert_eq!(
        fs::read(backup.join("settings-legacy-python.json")).unwrap(),
        original
    );
}

// Проверяет отклонение переименования, если исходник заменили после подтверждения.
#[test]
fn confirmed_rename_refuses_a_replaced_source() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut app = controller(&dir);
    let source = dir.path().join("source.pdf");
    let preserved = dir.path().join("saved.pdf");
    let target = dir.path().join("renamed.pdf");
    fs::write(&source, b"original").unwrap();
    app.import(vec![source.clone()], FolderMode::Folder)
        .unwrap();
    drain(&mut app);
    let confirmed = ConfirmedOperation::capture(PreparedOperation {
        request: OperationRequest::Rename(RenameRequest {
            pairs: vec![(source.clone(), "renamed.pdf".into())],
        }),
        files: app.queue.selected_files(true, false),
        hidden_checked: 0,
    })
    .unwrap();
    fs::rename(&source, &preserved).unwrap();
    fs::write(&source, b"replacement").unwrap();
    app.start_confirmed(confirmed).unwrap();
    drain(&mut app);
    assert_eq!(app.last_result.as_ref().unwrap().outcome(), Outcome::Failed);
    assert!(!target.exists());
    assert_eq!(fs::read(source).unwrap(), b"replacement");
    assert_eq!(fs::read(preserved).unwrap(), b"original");
}

// Проверяет, что автоматическая очистка убирает строки очереди и сохраняет файлы на диске.
#[test]
fn automatic_clear_only_removes_queue_not_disk() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut app = controller(&dir);
    app.settings.auto_clear_enabled = true;
    app.settings
        .auto_clear_by_operation
        .insert("rename".into(), true.into());
    let path = dir.path().join("a.pdf");
    fs::write(&path, b"source").unwrap();
    app.import(vec![path.clone()], FolderMode::Folder).unwrap();
    drain(&mut app);
    let files = app.queue.selected_files(true, false);
    app.start(PreparedOperation {
        request: OperationRequest::Rename(RenameRequest {
            pairs: vec![(path.clone(), "new.pdf".into())],
        }),
        files,
        hidden_checked: 0,
    })
    .unwrap();
    drain(&mut app);
    assert!(app.queue.rows().is_empty());
    assert_eq!(fs::read(dir.path().join("new.pdf")).unwrap(), b"source");
    app.undo_rename().unwrap();
    drain(&mut app);
    assert_eq!(fs::read(path).unwrap(), b"source");
    assert!(app.queue.rows().is_empty());
}

// Проверяет, что отмена восстанавливает только последнее ручное переименование.
#[test]
fn undo_restores_only_the_last_manual_rename() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut app = controller(&dir);
    let original = dir.path().join("first.pdf");
    fs::write(&original, b"source").unwrap();
    app.import(vec![original.clone()], FolderMode::Folder)
        .unwrap();
    drain(&mut app);
    let id = app.queue.rows()[0].id;
    app.manual_rename(id, "second.pdf").unwrap();
    app.manual_rename(id, "third.pdf").unwrap();
    app.undo_rename().unwrap();
    drain(&mut app);
    assert_eq!(app.queue.row(id).unwrap().item.name, "second.pdf");
    assert!(!original.exists());
    assert!(!dir.path().join("third.pdf").exists());
    assert!(!app.can_undo_rename());
}
