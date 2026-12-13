use multifora_platform::{
    journal::{normalize_log_value, Journal},
    profile::Profile,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "multifora-journal-{}-{}",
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
fn legacy_journal_and_export_keep_full_history() {
    let dir = TestDir::new();
    let profile = Profile::from_home(&dir.0);
    let legacy = profile.directory().join("lods");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("multifora_logs.txt"), "старые записи\n").unwrap();
    let journal = Journal::open(&profile, 1).unwrap();
    assert_eq!(journal.read(), "старые записи");
    assert!(!legacy.exists());
    journal.log("Запуск программы", "INFO").unwrap();
    journal.log("Ошибка", "WARNING").unwrap();
    let text = journal.read();
    assert!(text.contains("старые записи"));
    assert!(text.contains("[INFO] Запуск программы"));
    assert!(text.contains("[WARNING] Ошибка"));
    let target = journal.export(&dir.0.join("export")).unwrap();
    assert_eq!(target, dir.0.join("export.txt"));
    assert_eq!(fs::read_to_string(target).unwrap(), format!("{text}\n"));
    fs::remove_file(journal.path()).unwrap();
    assert!(!journal.read().contains("Запуск программы"));
    assert!(journal.read().contains("Ошибка"));
    assert_eq!(normalize_log_value("  а\nб\rв  "), "а б в");
}
