//! Проверка имён записей и распаковка архива ArtCraft.

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use multifora_core::{formats::Engine, unicode::casefold};
use zip::ZipArchive;

use super::invalid_data;
use crate::worker::Cancellation;

const EXPANDED_LIMIT: u64 = 16 * 1024 * 1024 * 1024;
const ENTRY_LIMIT: usize = 100_000;

fn archive_path(name: &str) -> io::Result<PathBuf> {
    let name = name.strip_suffix('/').unwrap_or(name);
    let mut path = PathBuf::new();
    if name.is_empty() || name.contains('\\') {
        return Err(invalid_data("Недопустимый путь ZIP"));
    }
    for part in name.split('/') {
        let device = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let reserved = matches!(
            device.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || device
            .strip_prefix("COM")
            .or_else(|| device.strip_prefix("LPT"))
            .is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(['.', ' '])
            || reserved
            || part
                .chars()
                .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        {
            return Err(invalid_data(format!("Небезопасный путь ZIP: {name}")));
        }
        path.push(part);
    }
    Ok(path)
}

/// Распаковывает проверенный ZIP во временный каталог установки.
pub(super) fn extract_archive(
    input: File,
    root: &Path,
    engine: Engine,
    cancel: &Cancellation,
) -> io::Result<()> {
    let mut archive = ZipArchive::new(input).map_err(io::Error::other)?;
    if archive.len() > ENTRY_LIMIT {
        return Err(invalid_data("Слишком много записей ZIP"));
    }
    let mut names = HashSet::new();
    let mut expanded = 0u64;
    let skip = format!("{}.exe", engine.id());
    let mut buffer = vec![0; 64 * 1024];
    for index in 0..archive.len() {
        cancel.checkpoint()?;
        let mut member = archive.by_index(index).map_err(io::Error::other)?;
        // Перед проверкой пути отклоняем имена с некорректным UTF-8.
        let member_name = member.name().map_err(io::Error::other)?;
        let relative = archive_path(member_name.as_ref())?;
        if member
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(invalid_data("Символическая ссылка в ZIP запрещена"));
        }
        if relative
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(&skip))
        {
            continue;
        }
        let key = casefold(&relative.to_string_lossy().replace('\\', "/"));
        if !names.insert(key) {
            return Err(invalid_data("Повторяющийся путь в ZIP"));
        }
        let target = root.join(relative);
        if member.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        expanded = expanded
            .checked_add(member.size())
            .ok_or_else(|| invalid_data("Размер ZIP превышен"))?;
        if expanded > EXPANDED_LIMIT {
            return Err(invalid_data("Распакованный архив слишком велик"));
        }
        fs::create_dir_all(target.parent().expect("archive root"))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)?;
        let mut written = 0u64;
        loop {
            cancel.checkpoint()?;
            let n = member.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            written += n as u64;
            if written > member.size() {
                return Err(invalid_data("Неверный размер записи ZIP"));
            }
            file.write_all(&buffer[..n])?;
        }
        if written != member.size() {
            return Err(invalid_data("Неверный размер записи ZIP"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::ScratchDir;
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn zip(dir: &Path, entries: &[(&str, &[u8])]) -> File {
        let path = dir.join("package.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, bytes) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        File::open(path).unwrap()
    }

    // Проверяет исключение GUI из архива и отклонение недопустимых путей и псевдонимов.
    #[test]
    fn archive_filters_gui_and_rejects_traversal_and_aliases() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path().join("package");
        fs::create_dir(&root).unwrap();
        let cancel = Cancellation::default();
        let archive = zip(
            dir.path(),
            &[
                ("nested/pdfcraft-cli.exe", b"cli"),
                ("nested/PdfCraft.exe", b"gui"),
                ("nested/NOTICE", b"notice"),
            ],
        );
        extract_archive(archive, &root, Engine::PdfCraft, &cancel).unwrap();
        assert_eq!(
            fs::read(root.join("nested/pdfcraft-cli.exe")).unwrap(),
            b"cli"
        );
        assert!(!root.join("nested/PdfCraft.exe").exists());
        for unsafe_path in [
            "../escape",
            "/absolute",
            "C:/file",
            "folder/../escape",
            "folder/CON.txt",
            "foo:stream",
            "foo\\bar",
            "a./b",
            "folder/LPT1",
        ] {
            assert!(archive_path(unsafe_path).is_err(), "{unsafe_path}");
        }
        let archive = zip(dir.path(), &[("case.txt", b"a"), ("CASE.txt", b"b")]);
        assert!(extract_archive(archive, &root, Engine::PdfCraft, &cancel).is_err());
        let archive = zip(dir.path(), &[("../escape", b"bad")]);
        assert!(extract_archive(archive, &root, Engine::PdfCraft, &cancel).is_err());
        assert!(!dir.path().join("escape").exists());
    }
}
