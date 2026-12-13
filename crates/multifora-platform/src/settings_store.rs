//! Atomic JSON persistence and migration of legacy profiles.
use crate::{filesystem::AtomicOutput, paths::normalized_path_key, profile::Profile};
use serde_json::{Map, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufReader, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn read_settings(path: &Path) -> io::Result<Option<Map<String, Value>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let value: Value = serde_json::from_reader(BufReader::new(file))
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    match value {
        Value::Object(data) => Ok(Some(data)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Settings root must be an object",
        )),
    }
}

/// Settings updates intentionally replace a previous profile, unlike user
/// document output. Staging is exclusive and on the same volume.
pub fn write_settings(path: &Path, data: &Map<String, Value>) -> io::Result<()> {
    write_settings_with(path, data, |source, target| fs::rename(source, target))
}

fn write_settings_with(
    path: &Path,
    data: &Map<String, Value>,
    replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let target = crate::paths::absolute_path(path)?;
    let output = AtomicOutput::new(&target)?;
    {
        let mut file = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(output.path())?;
        serde_json::to_writer_pretty(&mut file, data)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        file.flush()?;
        file.sync_all()?;
    }
    replace(output.path(), &target)
}

fn modified(path: &Path) -> io::Result<Option<SystemTime>> {
    match fs::metadata(path) {
        Ok(info) => info.modified().map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Copy the newest readable legacy profile strictly newer than the target.
/// Legacy files are never deleted; recheck target mtime before publication.
pub fn migrate_legacy_settings(
    target: &Path,
    candidates: &[PathBuf],
    mut report: impl FnMut(&Path, &io::Error),
) -> io::Result<bool> {
    let target_time = modified(target)?;
    let target_key = normalized_path_key(target)?;
    let mut newer = Vec::new();
    for candidate in candidates {
        match normalized_path_key(candidate) {
            Ok(key) if key == target_key => continue,
            Ok(_) => {}
            Err(error) => {
                report(candidate, &error);
                continue;
            }
        }
        match modified(candidate) {
            Ok(Some(time)) if target_time.is_none_or(|old| time > old) => {
                newer.push((time, candidate))
            }
            Ok(_) => {}
            Err(error) => report(candidate, &error),
        }
    }
    newer.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (time, candidate) in newer {
        let data = match read_settings(candidate) {
            Ok(Some(data)) => data,
            Ok(None) => continue,
            Err(error) => {
                report(candidate, &error);
                continue;
            }
        };
        if modified(target)?.is_some_and(|current| current >= time) {
            return Ok(false);
        }
        write_settings(target, &data)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn initialize_settings_path(
    profile: &Profile,
    mut report: impl FnMut(&Path, &io::Error),
) -> io::Result<PathBuf> {
    fs::create_dir_all(profile.directory())?;
    let target = profile.settings_path();
    if let Err(error) = migrate_legacy_settings(&target, &profile.legacy_settings(), &mut report) {
        report(&target, &error);
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            loop {
                let path = std::env::temp_dir().join(format!(
                    "multifora-settings-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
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

    fn data(value: i32) -> Map<String, Value> {
        Map::from_iter([("value".into(), Value::from(value))])
    }

    #[test]
    fn read_write_and_failed_publication_preserves_profile() {
        let dir = TestDir::new();
        let path = dir.0.join("profile.json");
        assert!(read_settings(&path).unwrap().is_none());
        write_settings(&path, &data(1)).unwrap();
        let error = write_settings_with(&path, &data(2), |_, _| {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "blocked"))
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(read_settings(&path).unwrap(), Some(data(1)));
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
        write_settings(&path, &data(3)).unwrap();
        assert_eq!(read_settings(&path).unwrap(), Some(data(3)));
        fs::write(&path, b"[]").unwrap();
        assert_eq!(
            read_settings(&path).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::write(&path, b"{").unwrap();
        assert_eq!(
            read_settings(&path).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn migration_skips_bad_newest_and_never_deletes_legacy() {
        let dir = TestDir::new();
        let profile = Profile::from_home(&dir.0);
        let candidates = profile.legacy_settings();
        for path in &candidates {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        write_settings(&candidates[0], &data(1)).unwrap();
        write_settings(&candidates[1], &data(2)).unwrap();
        fs::write(&candidates[2], b"broken").unwrap();
        for (index, path) in candidates.iter().enumerate() {
            let file = File::options().write(true).open(path).unwrap();
            file.set_modified(
                SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100 + index as u64),
            )
            .unwrap();
        }
        let mut errors = Vec::new();
        let target = initialize_settings_path(&profile, |p, _| errors.push(p.to_owned())).unwrap();
        assert_eq!(read_settings(&target).unwrap(), Some(data(2)));
        assert_eq!(errors, vec![candidates[2].clone()]);
        assert!(candidates.iter().all(|p| p.exists()));
        assert!(!migrate_legacy_settings(&target, &candidates, |_, _| {}).unwrap());
    }
}
