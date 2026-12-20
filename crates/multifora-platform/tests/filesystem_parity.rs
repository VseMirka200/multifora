#![cfg(any(windows, target_os = "linux"))]

use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Barrier},
    thread,
};

use multifora_core::rename_plan::{
    analyze_rename_plan, format_rename_plan_issues, resolve_rename_targets, RenameInput,
    RenameIssueKind, RenamePlanError,
};
use multifora_platform::{
    filesystem::{lexists, move_without_overwriting, AtomicOutput, ScratchDir},
    rename::rename_batch,
};

struct TestDir(ScratchDir);

impl TestDir {
    fn new() -> Self {
        Self(ScratchDir::new(&std::env::temp_dir()).unwrap())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, data).unwrap();
        path
    }

    fn count(&self) -> usize {
        fs::read_dir(self.0.path()).unwrap().count()
    }
}

use multifora_platform::paths::normalized_path_key;

fn pair(dir: &TestDir) -> [PathBuf; 2] {
    [
        dir.file("first.txt", b"first"),
        dir.file("second.txt", b"second"),
    ]
}

// Проверяет разрешение относительного пути и удаление временной папки при освобождении.
#[test]
fn scratch_dir_resolves_relative_parent_and_cleans_up() {
    let scratch = ScratchDir::new(Path::new(".")).unwrap();
    let path = scratch.path().to_owned();
    assert!(path.is_absolute());
    fs::write(path.join("temporary.txt"), b"temporary").unwrap();
    drop(scratch);
    assert!(!lexists(&path).unwrap());
}

// Проверяет, что обмен именами двух файлов сохраняет содержимое каждого.
#[test]
fn swap_names_without_losing_contents() {
    let dir = TestDir::new();
    let files = pair(&dir);
    let targets = [files[1].clone(), files[0].clone()];
    let mut completed = Vec::new();
    let outcome = rename_batch(
        &files,
        &targets,
        normalized_path_key,
        || false,
        |index| completed.push(index),
    )
    .unwrap();
    assert!(outcome.errors.is_empty());
    assert_eq!(
        outcome.successes,
        vec![(0, targets[0].clone()), (1, targets[1].clone())]
    );
    assert_eq!(completed, vec![0, 1]);
    assert_eq!(fs::read(&files[0]).unwrap(), b"second");
    assert_eq!(fs::read(&files[1]).unwrap(), b"first");
    assert_eq!(dir.count(), 2);
}

// Проверяет откат всей зависимой группы при отмене переименования.
#[test]
fn cancellation_rolls_back_dependent_batch() {
    let dir = TestDir::new();
    let files = pair(&dir);
    let targets = [files[1].clone(), files[0].clone()];
    let completed = Cell::new(0);
    let outcome = rename_batch(
        &files,
        &targets,
        normalized_path_key,
        || completed.get() > 0,
        |_| completed.set(completed.get() + 1),
    )
    .unwrap();
    assert!(outcome.cancelled);
    assert!(outcome.successes.is_empty());
    assert!(outcome.errors.is_empty());
    assert_eq!(completed.get(), 1);
    assert_eq!(fs::read(&files[0]).unwrap(), b"first");
    assert_eq!(fs::read(&files[1]).unwrap(), b"second");
    assert_eq!(dir.count(), 2);
}

// Проверяет сохранение завершённых независимых переименований при отмене.
#[test]
fn independent_cancellation_preserves_completed_changes() {
    let dir = TestDir::new();
    let files = pair(&dir);
    let targets = [dir.path("new1.txt"), dir.path("new2.txt")];
    let completed = Cell::new(false);
    let outcome = rename_batch(
        &files,
        &targets,
        normalized_path_key,
        || completed.get(),
        |_| completed.set(true),
    )
    .unwrap();
    assert!(outcome.cancelled);
    assert_eq!(outcome.successes, vec![(0, targets[0].clone())]);
    assert!(outcome.errors.is_empty());
    assert!(!files[0].exists());
    assert_eq!(fs::read(&targets[0]).unwrap(), b"first");
    assert_eq!(fs::read(&files[1]).unwrap(), b"second");
    assert!(!targets[1].exists());
}

// Проверяет откат без перезаписи занятого целевого файла.
#[test]
fn occupied_target_rolls_back_without_overwrite() {
    let dir = TestDir::new();
    let files = pair(&dir);
    let target = dir.path("target.txt");
    let targets = [files[1].clone(), target.clone()];
    let outcome = rename_batch(
        &files,
        &targets,
        normalized_path_key,
        || false,
        |_| fs::write(&target, b"external target").unwrap(),
    )
    .unwrap();
    assert!(outcome.successes.is_empty());
    assert_eq!(outcome.errors.len(), 1);
    assert_eq!(outcome.errors[0].0, 1);
    assert_eq!(outcome.errors[0].1.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&files[0]).unwrap(), b"first");
    assert_eq!(fs::read(&files[1]).unwrap(), b"second");
    assert_eq!(fs::read(target).unwrap(), b"external target");
    assert_eq!(dir.count(), 3);
}

// Проверяет, что при заблокированном откате результат сообщает, где сохранился файл.
#[test]
fn blocked_rollback_reports_preserved_path() {
    let dir = TestDir::new();
    let files = pair(&dir);
    let target = dir.path("target.txt");
    let targets = [files[1].clone(), target.clone()];
    let outcome = rename_batch(
        &files,
        &targets,
        normalized_path_key,
        || false,
        |_| {
            fs::write(&files[0], b"external source").unwrap();
            fs::write(&target, b"external target").unwrap();
        },
    )
    .unwrap();
    assert_eq!(
        outcome.errors.iter().map(|e| e.0).collect::<Vec<_>>(),
        vec![1, 0]
    );
    assert!(outcome
        .errors
        .iter()
        .all(|e| e.1.kind() == io::ErrorKind::AlreadyExists));
    assert_eq!(outcome.successes.len(), 1);
    assert_eq!(outcome.successes[0].0, 0);
    assert_eq!(fs::read(&outcome.successes[0].1).unwrap(), b"first");
    assert_eq!(fs::read(&files[0]).unwrap(), b"external source");
    assert_eq!(fs::read(&files[1]).unwrap(), b"second");
    assert_eq!(fs::read(target).unwrap(), b"external target");
    assert_eq!(dir.count(), 4);
}

// Проверяет перемещение каталогов и переименование с изменением только регистра.
#[test]
fn native_move_handles_directories_and_case_only_changes() {
    let dir = TestDir::new();
    let folder = dir.path("old");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("contents"), b"keep").unwrap();
    let new = dir.path("new");
    move_without_overwriting(&folder, &new).unwrap();
    assert_eq!(fs::read(new.join("contents")).unwrap(), b"keep");
    let source = dir.file("case.txt", b"keep");
    let target = dir.path("CASE.txt");
    move_without_overwriting(&source, &target).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    assert!(fs::read_dir(dir.0.path())
        .unwrap()
        .any(|entry| entry.unwrap().file_name() == "CASE.txt"));
}

// Проверяет, что конкурирующие операции публикации не перезаписывают результат друг друга.
#[test]
fn competing_publishers_never_overwrite() {
    let dir = TestDir::new();
    let destination = dir.path("result.txt");
    let ready = Arc::new(Barrier::new(2));
    let results = thread::scope(|scope| {
        let workers: Vec<_> = [b"first".as_slice(), b"second".as_slice()]
            .into_iter()
            .map(|data| {
                let ready = Arc::clone(&ready);
                let destination = &destination;
                scope.spawn(move || {
                    let output = AtomicOutput::new(destination).unwrap();
                    fs::write(output.path(), data).unwrap();
                    ready.wait();
                    (data, output.publish(false))
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    let winners: Vec<_> = results
        .iter()
        .filter(|(_, result)| result.is_ok())
        .collect();
    assert_eq!(winners.len(), 1);
    assert!(results
        .iter()
        .filter_map(|(_, result)| result.as_ref().err())
        .all(|error| error.kind() == io::ErrorKind::AlreadyExists));
    assert_eq!(fs::read(destination).unwrap(), winners[0].0);
    assert_eq!(dir.count(), 1);
}

// Проверяет очистку временного результата при отмене и при пустом выходном файле.
#[test]
fn cancelled_and_empty_output_cleanup() {
    let dir = TestDir::new();
    let existing = dir.file("existing.txt", b"original");
    {
        let output = AtomicOutput::new(&existing).unwrap();
        fs::write(output.path(), b"discard").unwrap();
    }
    assert_eq!(fs::read(&existing).unwrap(), b"original");
    assert_eq!(dir.count(), 1);
    let empty = dir.path("empty.txt");
    assert_eq!(
        AtomicOutput::new(&empty)
            .unwrap()
            .publish(false)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
    assert!(!empty.exists());
    assert_eq!(dir.count(), 1);
    AtomicOutput::new(&empty).unwrap().publish(true).unwrap();
    assert_eq!(fs::metadata(empty).unwrap().len(), 0);
    assert_eq!(dir.count(), 2);
    let output = AtomicOutput::new(&existing).unwrap();
    fs::write(output.path(), b"new").unwrap();
    assert_eq!(
        output.publish(false).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(existing).unwrap(), b"original");
    assert_eq!(dir.count(), 2);
}

fn input(source: &Path, name: &str) -> RenameInput {
    RenameInput {
        source: source.into(),
        folder: source.parent().unwrap().into(),
        requested_name: name.into(),
    }
}

// Проверяет разрешение конфликтов имён в порядке очереди.
#[test]
fn planning_resolves_conflicts_in_queue_order() {
    let dir = TestDir::new();
    let files = pair(&dir);
    dir.file("same.txt", b"external");
    dir.file("same_1.txt", b"external");
    let inputs = [input(&files[0], "same.txt"), input(&files[1], "same.txt")];
    let issues = analyze_rename_plan(&inputs, normalized_path_key, lexists).unwrap();
    assert_eq!(issues.len(), 4);
    assert_eq!(issues[0].kind, RenameIssueKind::DuplicateTarget);
    assert_eq!(
        issues[1].kind,
        RenameIssueKind::ExistingTarget { in_batch: false }
    );
    assert!(!issues.iter().any(|issue| issue.blocking()));
    assert!(format_rename_plan_issues(&issues, 1).contains("И ещё 3"));
    let targets = resolve_rename_targets(&inputs, normalized_path_key, lexists).unwrap();
    assert_eq!(
        targets,
        vec![dir.path("same_2.txt"), dir.path("same_3.txt")]
    );
    let invalid = [input(&files[0], "CON.txt")];
    assert!(analyze_rename_plan(&invalid, normalized_path_key, lexists).unwrap()[0].blocking());
    assert!(matches!(
        resolve_rename_targets(&invalid, normalized_path_key, lexists),
        Err(RenamePlanError::InvalidName { .. })
    ));
}

// Проверяет, что план разрешает освободившиеся имена и защищает остающиеся занятыми.
#[test]
fn planning_allows_vacated_but_not_unchanged_sources() {
    let dir = TestDir::new();
    let files = pair(&dir);
    let swap = [
        input(&files[0], "second.txt"),
        input(&files[1], "first.txt"),
    ];
    assert_eq!(
        resolve_rename_targets(&swap, normalized_path_key, lexists).unwrap(),
        vec![files[1].clone(), files[0].clone()]
    );
    let unchanged = [
        input(&files[0], "second.txt"),
        input(&files[1], "second.txt"),
    ];
    assert_eq!(
        resolve_rename_targets(&unchanged, normalized_path_key, lexists).unwrap(),
        vec![dir.path("second_1.txt"), files[1].clone()]
    );
    let duplicate = [input(&files[0], "a.txt"), input(&files[0], "b.txt")];
    assert!(matches!(
        resolve_rename_targets(&duplicate, normalized_path_key, lexists),
        Err(RenamePlanError::DuplicateSource)
    ));
}
