//! One-time byte-for-byte backup before settings or journal migration.
use crate::{
    filesystem::{lexists, move_without_overwriting, ScratchDir},
    profile::{Profile, LOG_FILENAME},
};
use std::{fs::File, io};

const BACKUP: &str = "rust-initial-profile-backup";
const COMPLETE: &str = "complete";

/// Preserve original files without parsing, then publish the complete snapshot
/// atomically on the same volume. Later startups never overwrite it.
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
    let [legacy_python, legacy_roaming, legacy_documents] = profile.legacy_settings();
    let sources = [
        ("settings-current.json", profile.settings_path()),
        ("settings-legacy-python.json", legacy_python),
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
    match move_without_overwriting(staging.path(), &destination) {
        Ok(()) => Ok(()),
        Err(_) if destination.join(COMPLETE).is_file() => {
            // Another startup already published its complete snapshot.
            Ok(())
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
