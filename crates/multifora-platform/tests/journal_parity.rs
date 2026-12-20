use multifora_platform::filesystem::ScratchDir;
use multifora_platform::{
    journal::{normalize_log_value, Journal},
    profile::Profile,
};
use std::fs;

// Проверяет полноту истории при чтении старого журнала и при экспорте.
#[test]
fn legacy_journal_and_export_keep_full_history() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = Profile::from_home(dir.path());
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
    let target = journal.export(&dir.path().join("export")).unwrap();
    assert_eq!(target, dir.path().join("export.txt"));
    assert_eq!(fs::read_to_string(target).unwrap(), format!("{text}\n"));
    fs::remove_file(journal.path()).unwrap();
    assert!(!journal.read().contains("Запуск программы"));
    assert!(journal.read().contains("Ошибка"));
    assert_eq!(normalize_log_value("  а\nб\rв  "), "а б в");
}

// Проверяет сохранение записи журнала в памяти при ошибке записи на диск.
#[test]
fn failed_disk_append_preserves_the_record_in_memory() {
    let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = Profile::from_home(dir.path());
    let journal = Journal::open(&profile, 1).unwrap();
    journal.log("Запуск", "INFO").unwrap();
    fs::remove_file(journal.path()).unwrap();
    fs::create_dir(journal.path()).unwrap();

    assert!(journal.log("Новая запись", "WARNING").is_err());
    let recent = journal.read_recent();
    assert!(recent.ends_with("[WARNING] Новая запись"));
    assert_eq!(recent.lines().count(), 1);
    assert!(!recent.contains("Запуск"));

    fs::remove_dir(journal.path()).unwrap();
    journal.log("Запись восстановлена", "INFO").unwrap();
    let written = fs::read_to_string(journal.path()).unwrap();
    assert!(written.ends_with("[INFO] Запись восстановлена\n"));
    assert_eq!(written.lines().count(), 1);
}
