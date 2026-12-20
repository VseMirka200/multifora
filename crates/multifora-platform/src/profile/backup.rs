//! Побайтовые снимки профиля перед миграцией и обновлениями.
use super::{Profile, LOG_FILENAME};
use crate::filesystem::{lexists, move_without_overwriting, ScratchDir};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const BACKUP: &str = "rust-initial-profile-backup";
const COMPLETE: &str = "complete";

/// Копирует исходные файлы без разбора и атомарно публикует снимок
/// на том же томе. При повторном запуске готовый снимок сохраняется.
pub fn backup_initial_profile(profile: &Profile) -> io::Result<()> {
    let directory = profile.directory();
    let destination = directory.join(BACKUP);
    if lexists(&destination)? {
        return if destination.join(COMPLETE).is_file() {
            Ok(())
        } else {
            Err(io::Error::other("Existing profile backup is incomplete"))
        };
    }
    match snapshot_profile(profile, &destination) {
        Err(_) if destination.join(COMPLETE).is_file() => Ok(()),
        result => result,
    }
}

/// Сохраняет отдельный снимок для каждой попытки обновления.
/// Исходный снимок миграции и предыдущие снимки обновлений сохраняются.
pub fn backup_before_update(profile: &Profile) -> io::Result<PathBuf> {
    let parent = profile.directory().join("rust-update-backups");
    fs::create_dir_all(&parent)?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let destination = parent.join(format!("{time}-{}", std::process::id()));
    snapshot_profile(profile, &destination)?;
    Ok(destination)
}

fn snapshot_profile(profile: &Profile, destination: &Path) -> io::Result<()> {
    let directory = profile.directory();
    let [legacy_local, legacy_roaming, legacy_documents] = profile.legacy_settings();
    let sources = [
        ("settings-current.json", profile.settings_path()),
        ("settings-legacy-python.json", legacy_local),
        ("settings-legacy-roaming.json", legacy_roaming),
        ("settings-legacy-documents.json", legacy_documents),
        ("journal-current.txt", profile.journal_path()),
        (
            "journal-legacy.txt",
            directory.join("lods").join(LOG_FILENAME),
        ),
    ];
    let staging = ScratchDir::new(&directory)?;
    for (name, source) in sources {
        let mut input = match File::open(&source) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if !input.metadata()?.is_file() {
            return Err(io::Error::other("Profile source is not a regular file"));
        }
        let mut output = File::create_new(staging.path().join(name))?;
        io::copy(&mut input, &mut output)?;
        output.sync_all()?;
    }
    let marker = File::create_new(staging.path().join(COMPLETE))?;
    marker.sync_all()?;
    drop(marker);
    move_without_overwriting(staging.path(), destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет точное сохранение исходных байтов и защиту резервной копии от перезаписи.
    #[test]
    fn preserves_original_bytes_and_never_replaces_backup() {
        let root = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(root.path());
        fs::create_dir_all(profile.directory().join("lods")).unwrap();
        fs::write(profile.settings_path(), b"{invalid json").unwrap();
        fs::write(
            profile.directory().join("lods").join(LOG_FILENAME),
            b"old log",
        )
        .unwrap();
        let [legacy, ..] = profile.legacy_settings();
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(&legacy, b"{\"unknown\":true}").unwrap();
        backup_initial_profile(&profile).unwrap();
        let backup = profile.directory().join(BACKUP);
        assert_eq!(
            fs::read(backup.join("settings-current.json")).unwrap(),
            b"{invalid json"
        );
        assert_eq!(
            fs::read(backup.join("settings-legacy-python.json")).unwrap(),
            b"{\"unknown\":true}"
        );
        assert_eq!(
            fs::read(backup.join("journal-legacy.txt")).unwrap(),
            b"old log"
        );
        fs::write(profile.settings_path(), b"new settings").unwrap();
        backup_initial_profile(&profile).unwrap();
        assert_eq!(
            fs::read(backup.join("settings-current.json")).unwrap(),
            b"{invalid json"
        );
        assert_eq!(fs::read(profile.settings_path()).unwrap(), b"new settings");
        assert!(legacy.is_file());
    }

    // Проверяет создание отдельной резервной копии текущего профиля при каждом обновлении.
    #[test]
    fn each_update_preserves_the_current_profile_separately() {
        let root = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(root.path());
        fs::create_dir_all(profile.directory()).unwrap();
        fs::write(profile.settings_path(), b"initial").unwrap();
        backup_initial_profile(&profile).unwrap();
        fs::write(profile.settings_path(), b"first update").unwrap();
        let first = backup_before_update(&profile).unwrap();
        fs::write(profile.settings_path(), b"second update").unwrap();
        let second = backup_before_update(&profile).unwrap();
        assert_ne!(first, second);
        assert!(first.join(COMPLETE).is_file());
        assert!(second.join(COMPLETE).is_file());
        assert_eq!(
            fs::read(first.join("settings-current.json")).unwrap(),
            b"first update"
        );
        assert_eq!(
            fs::read(second.join("settings-current.json")).unwrap(),
            b"second update"
        );
        assert_eq!(
            fs::read(
                profile
                    .directory()
                    .join(BACKUP)
                    .join("settings-current.json")
            )
            .unwrap(),
            b"initial"
        );
    }

    // Проверяет отклонение неполной резервной копии с сохранением её содержимого.
    #[test]
    fn rejects_incomplete_backup_without_overwriting_it() {
        let root = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(root.path());
        let backup = profile.directory().join(BACKUP);
        fs::create_dir_all(&backup).unwrap();
        fs::write(backup.join("settings-current.json"), b"partial").unwrap();
        assert!(backup_initial_profile(&profile).is_err());
        assert_eq!(
            fs::read(backup.join("settings-current.json")).unwrap(),
            b"partial"
        );
    }
}
