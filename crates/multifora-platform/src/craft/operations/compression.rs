//! Сжатие и безопасная замена исходного файла.

use super::{
    super::{frames::multiple_frames, CraftBridge, CraftOperation, CraftResult, CraftRunner},
    invalid, name, unchanged, unique, Operations,
};
use crate::{
    filesystem::{
        create_staging_dir, move_checked, move_without_overwriting, remove_checked,
        rename::write_recovery, ScratchDir,
    },
    metadata::{file_stamp, path_identity},
    paths::absolute_path,
    worker::Cancellation,
};
use multifora_core::{
    files::OperationFile,
    formats::{extension, supports_image_quality, CompressionKind, Engine, Format},
    merge::FileStamp,
    operations::{compressed_name, CompressionRequest, CompressionSize},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn check_replace_source(path: &Path, stamp: FileStamp) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let is_reparse = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let is_reparse = metadata.file_type().is_symlink();
    if is_reparse || !metadata.file_type().is_file() {
        return Err(invalid(
            "Замена через ссылку или точку повторной обработки запрещена",
        ));
    }
    unchanged(path, stamp)
}

fn replace_source(
    candidate: &Path,
    target: &Path,
    stamp: FileStamp,
    recovery_root: Option<&Path>,
) -> io::Result<Option<PathBuf>> {
    let identity = path_identity(target)?;
    check_replace_source(target, stamp)?;
    let name = target
        .file_name()
        .ok_or_else(|| invalid("Нет имени исходного файла"))?;
    let folder = target
        .parent()
        .ok_or_else(|| invalid("Нет папки исходного файла"))?;
    let recovery = create_staging_dir(folder)?;
    let backup = recovery.join(name);
    let report = match recovery_root
        .map(|root| {
            write_recovery(
                root,
                &[target.to_owned()],
                &[target.to_owned()],
                &[Some(backup.clone())],
            )
        })
        .transpose()
    {
        Ok(report) => report,
        Err(error) => {
            let _ = fs::remove_dir(&recovery);
            return Err(error);
        }
    };
    let cleanup = || {
        let _ = fs::remove_dir(&recovery);
        if let Some(report) = &report {
            let _ = fs::remove_file(report);
        }
    };
    if let Err(error) = move_checked(target, &backup, identity) {
        cleanup();
        return Err(error);
    }
    // Проверяем именно перемещённую запись. Освободившееся имя публикуем без замены.
    if let Err(error) = check_replace_source(&backup, stamp)
        .and_then(|()| move_without_overwriting(candidate, target))
    {
        return match move_checked(&backup, target, identity) {
            Ok(()) => {
                cleanup();
                Err(error)
            }
            Err(restore) => Err(io::Error::other(format!(
                "{error}. Не удалось восстановить исходное имя: {restore}. Файл сохранён: {}",
                backup.display()
            ))),
        };
    }
    if remove_checked(&backup, identity).is_err() {
        return Ok(Some(backup));
    }
    cleanup();
    Ok(None)
}

fn check_format(path: &Path, kind: CompressionKind) -> io::Result<()> {
    if kind.supports(path) {
        Ok(())
    } else {
        Err(invalid(format!(
            "Формат {} не подходит для выбранного типа сжатия",
            extension(path).unwrap_or("без расширения")
        )))
    }
}

fn compress_candidate<R: CraftRunner>(
    bridge: &mut CraftBridge<R>,
    path: &Path,
    req: &CompressionRequest,
    scratch: &ScratchDir,
    cancel: &Cancellation,
) -> io::Result<(PathBuf, u64, CraftResult)> {
    let ext = if matches!(Format::from_path(path), Some(Format::Jpg | Format::Jpeg)) {
        ".jpg".into()
    } else {
        extension(path).unwrap_or("").to_ascii_lowercase()
    };
    let candidate = scratch.path().join(format!("output{ext}"));
    let (engine, operation) = match req.compression_type {
        CompressionKind::Image => (
            Engine::PhotoCraft,
            CraftOperation::CompressImage {
                input: path,
                quality: supports_image_quality(path).then_some(req.level),
            },
        ),
        CompressionKind::Pdf => (
            Engine::PdfCraft,
            CraftOperation::CompressPdf {
                input: path,
                method: req.pdf_method,
            },
        ),
    };
    let result = bridge.produce(engine, operation, &candidate, cancel)?;
    let size = fs::metadata(&candidate)?.len();
    Ok((candidate, size, result))
}

/// Измеряет размер во временном каталоге, не публикуя результат и не меняя исходник.
pub fn measure_compression<R: CraftRunner>(
    bridge: &mut CraftBridge<R>,
    item: &OperationFile,
    req: &CompressionRequest,
    cancel: &Cancellation,
) -> io::Result<(u64, u64)> {
    cancel.checkpoint()?;
    let before = file_stamp(&item.path)?;
    check_format(&item.path, req.compression_type)?;
    let after = if req.compression_type == CompressionKind::Image && multiple_frames(&item.path)? {
        before.size
    } else {
        name(item)?;
        let scratch = ScratchDir::new(&std::env::temp_dir())?;
        let (_, size, _) = compress_candidate(bridge, &item.path, req, &scratch, cancel)?;
        size.min(before.size)
    };
    cancel.checkpoint()?;
    if file_stamp(&item.path)? != before {
        return Err(invalid("Исходный файл изменился во время оценки."));
    }
    Ok((before.size, after))
}

impl<R: CraftRunner> Operations<'_, R> {
    pub(super) fn compress(
        &mut self,
        item: &OperationFile,
        req: &CompressionRequest,
    ) -> io::Result<()> {
        check_format(&item.path, req.compression_type)?;
        let source = file_stamp(&item.path)?;
        if self
            .source_revisions
            .get(&item.path)
            .is_some_and(|expected| *expected != source)
        {
            return Err(invalid("Исходник изменился после подтверждения операции"));
        }
        if req.compression_type == CompressionKind::Image && multiple_frames(&item.path)? {
            self.warning(
                Some(item),
                "Сжатие изображения с несколькими кадрами пропущено; оригинал сохранён.".into(),
            );
            self.result.compression_sizes.push(CompressionSize {
                path: item.path.clone(),
                before: source.size,
                after: source.size,
            });
            return Ok(());
        }
        let replace = req.replaces_source();
        let folder = absolute_path(req.directory(&item.folder))?;
        let dest = if replace {
            absolute_path(&item.path)?
        } else {
            let ext = extension(&item.path).unwrap_or("").to_ascii_lowercase();
            unique(folder.join(compressed_name(name(item)?, &ext)))?
        };
        let scratch = ScratchDir::new(&folder)?;
        let (candidate, after, result) =
            compress_candidate(self.bridge, &item.path, req, &scratch, self.cancel)?;
        if after >= source.size {
            self.warning(Some(item), "Файл не стал меньше; оригинал сохранён.".into());
            self.result.compression_sizes.push(CompressionSize {
                path: item.path.clone(),
                before: source.size,
                after: source.size,
            });
            return Ok(());
        }
        self.cancel.checkpoint()?;
        if replace {
            if let Some(backup) = replace_source(&candidate, &dest, source, self.recovery_root)? {
                self.warning(
                    Some(item),
                    format!("Исходная копия осталась в {}", backup.display()),
                );
            }
            self.result
                .updated_files
                .push((item.clone(), item.path.clone()));
        } else {
            move_without_overwriting(&candidate, &dest)?;
            self.add(&dest)?;
        }
        self.warnings(Some(item), result);
        self.result.compression_sizes.push(CompressionSize {
            path: dest,
            before: source.size,
            after,
        });
        self.status(format!(
            "{}: размер уменьшен на {:.1}%",
            name(item)?,
            100.0 * (source.size - after) as f64 / source.size as f64
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::rename::recovery_reports;

    // Проверяет наличие обязательной записи восстановления при замене и её удаление после восстановления.
    #[test]
    fn replacement_requires_a_recovery_record_and_cleans_it_after_restore() {
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let original = scratch.path().join("source.pdf");
        fs::write(&original, b"original").unwrap();
        let stamp = file_stamp(&original).unwrap();
        let missing = scratch.path().join("missing.pdf");
        let invalid_recovery = scratch.path().join("not-a-directory");
        fs::write(&invalid_recovery, b"occupied").unwrap();
        assert!(replace_source(&missing, &original, stamp, Some(&invalid_recovery)).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"original");

        let recovery = scratch.path().join("recovery");
        assert!(replace_source(&missing, &original, stamp, Some(&recovery)).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert!(recovery_reports(&recovery).unwrap().is_empty());
    }
}
