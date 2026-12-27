use std::{collections::HashSet, fs, path::PathBuf};

use jiff::civil::Date;
use multifora_app::{
    queue::{Page, Queue, SortColumn},
    rename_preview::refresh_rename,
};
use multifora_core::{
    files::OperationFile,
    formats::{Category, FileType, Format},
    operations::OperationResult,
    templates::RenameRule,
};
use multifora_platform::{
    filesystem::ScratchDir,
    metadata::{read_file_item, RenameMetadataCache},
};
use serde_json::json;

fn add(queue: &mut Queue, root: &std::path::Path, name: &str) -> multifora_core::queue::QueueId {
    let path = root.join(name);
    fs::write(&path, name).unwrap();
    queue
        .append(read_file_item(&path, true).unwrap())
        .unwrap()
        .unwrap()
}
fn names(queue: &Queue) -> Vec<String> {
    queue
        .rows()
        .iter()
        .map(|row| row.item.name.to_string_lossy().into_owned())
        .collect()
}

// Проверяет, что фильтр сохраняет выделение скрытых строк.
#[test]
fn filters_keep_hidden_selection() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let a = add(&mut queue, dir.path(), "Straße02.pdf");
    let b = add(&mut queue, dir.path(), "photo.jpg");
    let c = add(&mut queue, dir.path(), "report10.pdf");
    queue.set_checked(b, true);
    queue.filter.page = Page::Convert;
    queue.filter.category = Some(Category::Document);
    queue.filter.source = Some(Format::Pdf);
    assert_eq!(queue.visible_ids(true), vec![a, c]);
    assert_eq!(queue.selected_ids(true, false), (vec![], 1));
    let counts = queue.counts();
    assert_eq!(
        (
            counts.total,
            counts.visible,
            counts.checked,
            counts.hidden_checked
        ),
        (3, 2, 0, 1)
    );
    queue.check_visible(true, true);
    assert_eq!(queue.selected_ids(true, false), (vec![a, c], 1));
    let counts = queue.counts();
    assert_eq!((counts.checked, counts.hidden_checked), (2, 1));
    assert_eq!(
        counts.total_bytes - counts.checked_bytes,
        queue.row(b).unwrap().item.size
    );
    queue.filter.query = "STRASSE".into();
    assert_eq!(queue.visible_ids(true), vec![a]);
    queue.filter.types.remove(&FileType::Document);
    assert!(queue.visible_ids(true).is_empty());
    queue.filter.reset();
    assert_eq!(queue.selected_ids(true, true), (vec![a, c], 1));
}

// Проверяет обновление кешированных представлений очереди при изменении элементов и отметок.
#[test]
fn cached_queue_views_follow_check_and_item_changes() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let a = add(&mut queue, dir.path(), "a.pdf");
    let b = add(&mut queue, dir.path(), "b.pdf");
    assert_eq!(queue.counts().total_bytes, 10);
    assert_eq!(queue.selected_ids(true, true).0, [a, b]);

    queue.set_checked(b, true);
    assert_eq!(queue.counts().checked, 1);
    assert_eq!(queue.selected_ids(true, true).0, [b]);
    queue.row_mut(b).unwrap().item.size = 50;
    assert_eq!(queue.counts().checked_bytes, 50);
    queue.filter.query = "a.pdf".into();
    assert_eq!(queue.counts().hidden_checked, 1);
    assert!(queue.selected_ids(true, true).0.is_empty());

    queue.set_checked(b, false);
    assert_eq!(queue.counts().hidden_checked, 0);
    assert_eq!(queue.selected_ids(true, true).0, [a]);
    queue.remove(&HashSet::from([a]));
    assert_eq!(queue.counts().total, 1);
    assert!(queue.selected_ids(true, true).0.is_empty());
}

// Проверяет фильтрацию известных расширений, каталогов и остальных файлов.
#[test]
fn extension_filter_handles_known_suffixes_folders_and_other_files() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let pdf = add(&mut queue, dir.path(), "report.PDF");
    let other = add(&mut queue, dir.path(), "report.multifora-test");
    // Имя папки оканчивается расширением известного формата.
    let folder = dir.path().join("archive.pdf");
    fs::create_dir(&folder).unwrap();
    let folder = queue
        .append(read_file_item(&folder, true).unwrap())
        .unwrap()
        .unwrap();

    for (extension, id) in [
        (".pdf", pdf),
        ("__otherext__", other),
        ("__folder__", folder),
    ] {
        queue.filter.extensions = HashSet::from([extension.to_owned()]);
        assert_eq!(queue.visible_ids(true), vec![id]);
        assert_eq!(queue.counts().visible, 1);
    }
    queue.filter.reset();
    assert_eq!(queue.visible_ids(true), vec![pdf, other, folder]);
}

// Проверяет три состояния естественной сортировки и перестановку при скрытых строках.
#[test]
fn natural_sort_three_clicks_and_hidden_row_reorder() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let a = add(&mut queue, dir.path(), "file10.pdf");
    let hidden = add(&mut queue, dir.path(), "photo.jpg");
    let b = add(&mut queue, dir.path(), "file2.pdf");
    queue.filter.page = Page::Merge;
    assert!(!queue.reorder_visible(&[a, hidden], true));
    assert!(queue.reorder_visible(&[b, a], true));
    assert_eq!(names(&queue), ["file2.pdf", "photo.jpg", "file10.pdf"]);
    queue.toggle_sort(SortColumn::Name);
    assert_eq!(names(&queue), ["file2.pdf", "file10.pdf", "photo.jpg"]);
    queue.toggle_sort(SortColumn::Name);
    assert_eq!(names(&queue), ["photo.jpg", "file10.pdf", "file2.pdf"]);
    queue.toggle_sort(SortColumn::Name);
    assert!(queue.sort.is_none());
    assert_eq!(names(&queue), ["photo.jpg", "file10.pdf", "file2.pdf"]);
}

// Проверяет одновременное обновление при обмене путями с сохранением идентификаторов и отметок.
#[test]
fn swap_updates_are_simultaneous_and_preserve_ids_and_checks() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let a = add(&mut queue, dir.path(), "a.pdf");
    let b = add(&mut queue, dir.path(), "b.pdf");
    queue.set_checked(a, true);
    let source_a = OperationFile::from(&queue.row(a).unwrap().item);
    let source_b = OperationFile::from(&queue.row(b).unwrap().item);
    let result = OperationResult {
        updated_files: vec![
            (source_a.clone(), source_b.path.clone()),
            (source_b, source_a.path),
        ],
        ..OperationResult::default()
    };
    assert!(queue.apply_result(&result, true).is_empty());
    assert_eq!(queue.row(a).unwrap().item.name, "b.pdf");
    assert_eq!(queue.row(b).unwrap().item.name, "a.pdf");
    assert!(queue.row(a).unwrap().checked);
    assert!(!queue.row(b).unwrap().checked);
    assert_eq!(queue.keys().len(), 2);
}

// Проверяет разрешение реальных конфликтов имён в предпросмотре без изменения файлов.
#[test]
fn preview_resolves_real_conflicts_without_touching_files() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let a = add(&mut queue, dir.path(), "a.pdf");
    let b = add(&mut queue, dir.path(), "b.pdf");
    queue.filter.page = Page::Rename;
    let data = json!({"template":"same"});
    let rule = RenameRule::from_data("Пользовательский шаблон", data.as_object().unwrap()).unwrap();
    let preview = refresh_rename(
        &mut queue,
        &rule,
        Date::new(2026, 12, 14).unwrap(),
        &mut RenameMetadataCache::default(),
    )
    .unwrap();
    assert!(preview.can_start());
    assert_eq!(preview.issues.len(), 2);
    let request = preview.request.unwrap();
    assert_ne!(request.pairs[0].1, request.pairs[1].1);
    assert_eq!(
        queue.row(a).unwrap().preview.name,
        request.pairs[0].1.as_str()
    );
    assert_eq!(
        queue.row(b).unwrap().preview.name,
        request.pairs[1].1.as_str()
    );
    assert!(dir.path().join("a.pdf").exists());
    assert!(dir.path().join("b.pdf").exists());
}

#[test]
fn remove_chars_preview_uses_the_full_folder_name() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let folder = dir.path().join("ОП.08-01-Учебно");
    fs::create_dir(&folder).unwrap();
    let folder_id = queue
        .append(read_file_item(&folder, true).unwrap())
        .unwrap()
        .unwrap();
    let file_id = add(&mut queue, dir.path(), "ОП.08-02-Теория");
    queue.filter.page = Page::Rename;

    for (position, expected) in [("start", "-01-Учебно"), ("end", "ОП.08-01-У")] {
        let data = json!({"position": position, "count": 5});
        let rule = RenameRule::from_data("Удалить символы", data.as_object().unwrap()).unwrap();
        let preview = refresh_rename(
            &mut queue,
            &rule,
            Date::new(2026, 12, 14).unwrap(),
            &mut RenameMetadataCache::default(),
        )
        .unwrap();
        assert!(preview.can_start(), "{position}");
        assert_eq!(queue.row(folder_id).unwrap().preview.name, expected);
        assert_eq!(queue.row(file_id).unwrap().preview.name, "ОП.08-02-Теория");
        assert_eq!(
            preview.request.unwrap().pairs,
            [(folder.clone(), expected.to_owned())]
        );
    }
}

// Проверяет сохранение отсутствующих файлов в очереди объединения и их удаление в остальных режимах.
#[test]
fn missing_files_are_retained_in_merge_and_removed_elsewhere() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let id = add(&mut queue, dir.path(), "gone.pdf");
    let path = PathBuf::from(&queue.row(id).unwrap().item.path);
    fs::remove_file(path).unwrap();
    queue.filter.page = Page::Merge;
    assert_eq!(queue.remove_missing_files(), 0);
    queue.filter.page = Page::Home;
    assert_eq!(queue.remove_missing_files(), 1);
    assert!(queue.rows().is_empty());
}

// Проверяет согласованность индекса строк после изменений очереди.
#[test]
fn row_index_stays_consistent_after_mutations() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut queue = Queue::default();
    let a = add(&mut queue, dir.path(), "z.pdf");
    let b = add(&mut queue, dir.path(), "a.pdf");
    let c = add(&mut queue, dir.path(), "b.pdf");
    queue.toggle_sort(SortColumn::Name);
    assert_eq!(queue.row(a).unwrap().item.name, "z.pdf");
    assert_eq!(queue.rows()[0].id, b);
    assert!(queue.reorder_visible(&[c, a, b], false));
    queue.set_checked(a, true);
    assert!(queue.row(a).unwrap().checked);
    queue.remove(&HashSet::from([c]));
    assert!(queue.row(c).is_none());
    assert_eq!(queue.row(b).unwrap().item.name, "a.pdf");
    assert_eq!(
        queue.selected_files(true, false)[0].path,
        queue.row(a).unwrap().item.path
    );
    queue.clear();
    assert!(queue.row(a).is_none());
    let d = add(&mut queue, dir.path(), "new.pdf");
    assert_ne!(d, a);
    assert_eq!(queue.row(d).unwrap().id, d);
}
