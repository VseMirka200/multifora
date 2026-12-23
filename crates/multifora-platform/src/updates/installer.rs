//! Загрузка, проверка и запуск установщика обновления.

use std::{
    cmp::Ordering,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use digest_io::IoWrapper;
use reqwest::{
    blocking::{Client, Response},
    Url,
};
use sha2::{Digest, Sha256};

use super::{
    approved, authenticode, check, client, invalid, publisher_configured, Asset, Channel,
    UpdateCheck, INSTALLER_PREFIX,
};
use crate::{filesystem::ScratchDir, version::version_key, worker::Cancellation};

/// Проверяет подпись, канал и версию пакета перед публикацией.
pub fn verify_release_installer(path: &Path, channel: Channel, version: &str) -> io::Result<()> {
    let version = version_key(version).ok_or_else(|| invalid("Некорректная версия установщика"))?;
    verify_signed_installer(path, &locked_installer(path)?, channel, version)
}

fn open_asset(client: &Client, asset: &Asset) -> io::Result<Response> {
    let url = Url::parse(&asset.url).map_err(io::Error::other)?;
    if !approved(&url, false) {
        return Err(invalid("Недопустимый URL обновления"));
    }
    client
        .get(url)
        .send()
        .and_then(Response::error_for_status)
        .map_err(io::Error::other)
}

fn write_asset(
    mut source: impl Read,
    asset: &Asset,
    target: &Path,
    cancel: &Cancellation,
    status: &mut dyn FnMut(String),
) -> io::Result<String> {
    let mut file = File::create_new(target)?;
    let mut buffer = vec![0u8; asset.size.min(128 * 1024) as usize];
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut next_percent = 0;
    loop {
        cancel.checkpoint()?;
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total = total
            .checked_add(count as u64)
            .ok_or_else(|| invalid("Переполнение размера"))?;
        if total > asset.size {
            return Err(invalid("Превышен размер файла выпуска"));
        }
        hash.update(&buffer[..count]);
        file.write_all(&buffer[..count])?;
        let percent = 100 * total / asset.size;
        if percent >= next_percent {
            status(format!("Загрузка {}: {percent}%", asset.name));
            next_percent = percent + 5;
        }
    }
    if total != asset.size {
        return Err(invalid("Размер загруженного файла не совпадает"));
    }
    file.sync_all()?;
    Ok(hex::encode(hash.finalize()))
}
fn verify_checksum(text: &str, name: &str, digest: &str) -> io::Result<()> {
    let parts = text.split_whitespace().collect::<Vec<_>>();
    if parts.len() != 2
        || parts[0].len() != 64
        || !parts[0].bytes().all(|b| b.is_ascii_hexdigit())
        || parts[1] != name
    {
        return Err(invalid("Некорректное имя или формат контрольной суммы"));
    }
    if !parts[0].eq_ignore_ascii_case(digest) {
        return Err(invalid("Контрольная сумма установщика не совпадает"));
    }
    Ok(())
}

pub struct PreparedInstaller {
    scratch: ScratchDir,
    path: PathBuf,
    channel: Channel,
    version: [u64; 3],
    size: u64,
    digest: String,
}

fn locked_installer(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        options.share_mode(FILE_SHARE_READ);
    }
    options.open(path)
}

fn verify_signed_installer(
    path: &Path,
    file: &File,
    channel: Channel,
    [major, minor, patch]: [u64; 3],
) -> io::Result<()> {
    authenticode::verify(path, file)?;
    let expected = [major, minor, patch, channel.installer_revision()];
    if authenticode::installer_version(path)? != expected {
        return Err(invalid("Подписанный установщик другого канала или версии"));
    }
    Ok(())
}

impl PreparedInstaller {
    fn verified_file(&self) -> io::Result<File> {
        let mut file = locked_installer(&self.path)?;
        if file.metadata()?.len() != self.size {
            return Err(invalid("Размер подготовленного установщика изменился"));
        }
        let mut hash = IoWrapper(Sha256::new());
        let copied = io::copy(&mut (&mut file).take(self.size + 1), &mut hash)?;
        if copied != self.size || hex::encode(hash.0.finalize()) != self.digest {
            return Err(invalid("Подготовленный установщик изменился"));
        }
        use std::io::Seek;
        file.rewind()?;
        Ok(file)
    }

    pub fn launch(
        self,
        executable: &Path,
        backup_profile: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<String> {
        if Channel::installed(executable) != Some(self.channel)
            || version_key(env!("CARGO_PKG_VERSION")).is_none_or(|current| self.version <= current)
        {
            return Err(invalid(
                "Нельзя установить обновление: канал или версия изменились",
            ));
        }
        let name = self
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let verified = self.verified_file()?;
        verify_signed_installer(&self.path, &verified, self.channel, self.version)?;
        backup_profile()?;
        launch_native_installer(&self.path)?;
        drop(verified);
        // После успешного запуска установщик должен оставаться доступным при выходе Multifora.
        // При ошибке запуска ScratchDir удалит временные файлы.
        std::mem::forget(self.scratch);
        Ok(name)
    }
}
#[cfg(windows)]
fn launch_native_installer(path: &Path) -> io::Result<()> {
    crate::shell::launch_installer_elevated(path)
}

#[cfg(not(windows))]
fn launch_native_installer(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Windows only"))
}

/// Загружает и проверяет установщик во временном каталоге.
pub fn prepare(
    expected: &UpdateCheck,
    executable: &Path,
    cancel: &Cancellation,
    status: &mut dyn FnMut(String),
) -> io::Result<PreparedInstaller> {
    if !publisher_configured() {
        return Err(invalid(
            "В этой сборке не настроен сертификат издателя обновлений",
        ));
    }
    if Channel::installed(executable) != Some(expected.channel) {
        return Err(invalid(
            "Обновление доступно только установленной версии того же канала",
        ));
    }
    let actual = check(&expected.current, expected.channel, cancel)?;
    if actual.latest != expected.latest || actual.comparison != Some(Ordering::Less) {
        return Err(invalid("Версия изменилась. Проверьте обновления ещё раз."));
    }
    let client = client(false)?;
    let staging = std::env::temp_dir().join("Multifora").join("updates");
    clean_old_installers(&staging);
    stage(actual, &staging, cancel, status, |asset| {
        open_asset(&client, asset)
    })
}

fn clean_old_installers(staging: &Path) {
    const AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
    let Ok(directories) = fs::read_dir(staging) else {
        return;
    };
    for folder in directories.flatten() {
        let Ok(kind) = folder.file_type() else {
            continue;
        };
        if !kind.is_dir()
            || !folder
                .file_name()
                .to_string_lossy()
                .starts_with(".__multifora_")
        {
            continue;
        }
        let Ok(metadata) = folder.metadata() else {
            continue;
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        if !metadata
            .modified()
            .ok()
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age >= AGE)
        {
            continue;
        }
        let Ok(files) = fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            let installer = name.strip_suffix(".sha256").unwrap_or(&name);
            let known = [
                INSTALLER_PREFIX,
                Channel::Preview.legacy_installer_prefix(),
                Channel::Production.legacy_installer_prefix(),
            ]
            .into_iter()
            .any(|prefix| {
                installer
                    .strip_prefix(prefix)
                    .and_then(|name| name.strip_prefix('-'))
                    .and_then(|name| name.strip_suffix(".exe"))
                    .and_then(version_key)
                    .is_some()
            });
            if known && file.file_type().is_ok_and(|kind| kind.is_file()) {
                let _ = fs::remove_file(file.path());
            }
        }
        let _ = fs::remove_dir(folder.path());
    }
}

fn stage<R: Read>(
    release: UpdateCheck,
    temporary_parent: &Path,
    cancel: &Cancellation,
    status: &mut dyn FnMut(String),
    mut open: impl FnMut(&Asset) -> io::Result<R>,
) -> io::Result<PreparedInstaller> {
    let (installer, checksum) = release
        .assets
        .ok_or_else(|| invalid("Нет установщика того же канала с контрольной суммой"))?;
    cancel.checkpoint()?;
    let scratch = ScratchDir::new(temporary_parent)?;
    let path = scratch.path().join(&installer.name);
    let checksum_path = scratch.path().join(&checksum.name);
    write_asset(open(&checksum)?, &checksum, &checksum_path, cancel, status)?;
    cancel.checkpoint()?;
    let digest = write_asset(open(&installer)?, &installer, &path, cancel, status)?;
    verify_checksum(
        &fs::read_to_string(checksum_path)?,
        &installer.name,
        &digest,
    )?;
    cancel.checkpoint()?;
    Ok(PreparedInstaller {
        scratch,
        path,
        channel: release.channel,
        version: release
            .version
            .ok_or_else(|| invalid("Нет версии обновления"))?,
        size: installer.size,
        digest,
    })
}
#[cfg(test)]
mod tests;
