use multifora::rename;
use std::fs;
use std::path::PathBuf;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().simple().to_string());
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// Сценарии из tests/operations/test_rename_transaction.py в main.
#[test]
fn occupied_target_during_transaction_restores_originals() {
    let fixture = Fixture::new();
    let first = fixture.file("first.txt", b"first");
    let second = fixture.file("second.txt", b"second");
    let target = fixture.0.join("target.txt");
    let entries = rename::plan(
        &[first.clone(), second.clone()],
        &["second.txt".into(), "target.txt".into()],
    )
    .unwrap();
    let result = rename::execute(
        &entries,
        || false,
        |_| fs::write(&target, b"external target").unwrap(),
    )
    .unwrap();
    assert_eq!(result.completed, [false, false]);
    assert_eq!(result.actual_paths, [first.clone(), second.clone()]);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].0, 1);
    assert_eq!(fs::read(first).unwrap(), b"first");
    assert_eq!(fs::read(second).unwrap(), b"second");
    assert_eq!(fs::read(target).unwrap(), b"external target");
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 3);
}

#[test]
fn blocked_rollback_reports_preserved_file() {
    let fixture = Fixture::new();
    let first = fixture.file("first.txt", b"first");
    let second = fixture.file("second.txt", b"second");
    let target = fixture.0.join("target.txt");
    let entries = rename::plan(
        &[first.clone(), second.clone()],
        &["second.txt".into(), "target.txt".into()],
    )
    .unwrap();
    let result = rename::execute(
        &entries,
        || false,
        |_| {
            fs::write(&first, b"external source").unwrap();
            fs::write(&target, b"external target").unwrap();
        },
    )
    .unwrap();
    assert_eq!(result.completed, [false, false]);
    assert_eq!(result.errors.len(), 2);
    assert_eq!(result.errors[0].0, 1);
    assert_eq!(result.errors[1].0, 0);
    assert_ne!(result.actual_paths[0], first);
    assert_eq!(result.actual_paths[1], second);
    assert_eq!(fs::read(&result.actual_paths[0]).unwrap(), b"first");
    assert_eq!(fs::read(first).unwrap(), b"external source");
    assert_eq!(fs::read(second).unwrap(), b"second");
    assert_eq!(fs::read(target).unwrap(), b"external target");
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 4);
}

#[test]
fn independent_cancellation_keeps_completed_changes() {
    let fixture = Fixture::new();
    let first = fixture.file("first.txt", b"first");
    let second = fixture.file("second.txt", b"second");
    let target = fixture.0.join("renamed-first.txt");
    let entries = rename::plan(
        &[first.clone(), second.clone()],
        &["renamed-first.txt".into(), "renamed-second.txt".into()],
    )
    .unwrap();
    let stop = std::cell::Cell::new(false);
    let result = rename::execute(&entries, || stop.get(), |_| stop.set(true)).unwrap();
    assert!(result.cancelled);
    assert_eq!(result.completed, [true, false]);
    assert_eq!(result.actual_paths, [target.clone(), second.clone()]);
    assert!(!first.exists());
    assert_eq!(fs::read(target).unwrap(), b"first");
    assert_eq!(fs::read(second).unwrap(), b"second");
}
