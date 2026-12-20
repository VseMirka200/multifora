//! Переименование отдельной строки требует свободного целевого имени.
//! Автоматический суффикс применяется только при пакетном переименовании.
use std::{collections::HashSet, io, path::Path};

use multifora_core::{
    files::OperationFile, operations::OperationResult, queue::QueueId,
    rename::validate_windows_name,
};
use multifora_platform::{
    filesystem::move_without_overwriting, metadata::path_identity, rename::RenameUndo,
};

use crate::queue::Queue;

pub fn manual_rename(queue: &mut Queue, id: QueueId, new_name: &str) -> io::Result<Vec<String>> {
    manual_rename_recorded(queue, id, new_name).map(|(warnings, _)| warnings)
}

pub(crate) fn manual_rename_recorded(
    queue: &mut Queue,
    id: QueueId,
    new_name: &str,
) -> io::Result<(Vec<String>, RenameUndo)> {
    let row = queue
        .row(id)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Элемент не найден"))?;
    let name = new_name.trim();
    validate_windows_name(name)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    if row.item.name == name {
        return Ok((Vec::new(), RenameUndo::default()));
    }
    let source = OperationFile::from(&row.item);
    let target = source.folder.join(name);
    let identity = path_identity(&source.path)?;
    move_without_overwriting(&source.path, &target).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(error.kind(), "Файл с таким именем уже существует")
        } else {
            error
        }
    })?;
    let mut undo = RenameUndo::default();
    undo.record(&source, &target, Some(identity));
    let result = OperationResult {
        updated_files: vec![(source, target)],
        ..Default::default()
    };
    Ok((queue.apply_result(&result, false), undo))
}

#[derive(Debug, Default)]
pub struct Removal {
    pub removed: usize,
    pub recycled: usize,
    pub errors: Vec<String>,
}

/// При ошибке строка остаётся в очереди. Перемещение папок в корзину
/// требует отдельного подтверждения вызывающей стороны.
pub fn remove_selected(
    queue: &mut Queue,
    ids: &HashSet<QueueId>,
    recycle_files: bool,
    recycle_folders: bool,
    mut recycle: impl FnMut(&Path) -> io::Result<()>,
) -> Removal {
    let mut report = Removal::default();
    let mut removed = HashSet::new();
    for row in queue.rows() {
        if !ids.contains(&row.id) {
            continue;
        }
        let recycle_item = if row.item.is_file {
            recycle_files
        } else {
            recycle_folders
        };
        if recycle_item {
            match recycle(&row.item.path) {
                Ok(()) => report.recycled += 1,
                Err(error) => {
                    report
                        .errors
                        .push(format!("{}: {error}", row.item.path.display()));
                    continue;
                }
            }
        }
        removed.insert(row.id);
    }
    report.removed = removed.len();
    queue.remove(&removed);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use multifora_platform::{filesystem::ScratchDir, metadata::read_file_item};

    // Проверяет сохранение строк с ошибками и защиту каталогов от удаления по умолчанию.
    #[test]
    fn removal_keeps_failed_rows_and_does_not_recycle_folders_by_default() {
        let temp = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let file = temp.path().join("file.txt");
        let failed = temp.path().join("failed.txt");
        let folder = temp.path().join("folder");
        std::fs::write(&file, b"file").unwrap();
        std::fs::write(&failed, b"failed").unwrap();
        std::fs::create_dir(&folder).unwrap();
        let mut queue = Queue::default();
        let ids = [&file, &failed, &folder].map(|path| {
            queue
                .append(read_file_item(path, true).unwrap())
                .unwrap()
                .unwrap()
        });
        let mut called = Vec::new();
        let result = remove_selected(
            &mut queue,
            &ids.into_iter().collect(),
            true,
            false,
            |path| {
                called.push(path.to_owned());
                if path == failed {
                    Err(io::Error::other("shell refused"))
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(called, vec![file, failed]);
        assert_eq!(
            (result.removed, result.recycled, result.errors.len()),
            (2, 1, 1)
        );
        assert_eq!(queue.rows()[0].id, ids[1]);
        assert!(folder.exists());
    }

    // Проверяет отказ при конфликте ручного переименования и сохранение идентичности объекта.
    #[test]
    fn manual_rename_refuses_conflicts_and_preserves_identity() {
        let temp = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let source = temp.path().join("source.txt");
        let taken = temp.path().join("taken.txt");
        std::fs::write(&source, b"source").unwrap();
        std::fs::write(&taken, b"taken").unwrap();
        let mut queue = Queue::default();
        let id = queue
            .append(read_file_item(&source, true).unwrap())
            .unwrap()
            .unwrap();
        queue.set_checked(id, true);
        assert!(manual_rename(&mut queue, id, "taken.txt").is_err());
        assert!(manual_rename(&mut queue, id, "../escape.txt").is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"source");
        assert_eq!(std::fs::read(&taken).unwrap(), b"taken");
        manual_rename(&mut queue, id, "SOURCE.txt").unwrap();
        assert_eq!(queue.row(id).unwrap().item.name, "SOURCE.txt");
        assert_eq!(
            std::fs::read(temp.path().join("SOURCE.txt")).unwrap(),
            b"source"
        );
        manual_rename(&mut queue, id, "новое.txt").unwrap();
        assert_eq!(
            queue.row(id).unwrap().item.path,
            temp.path().join("новое.txt")
        );
        assert!(queue.row(id).unwrap().checked);
        assert!(!source.exists());
        assert_eq!(
            std::fs::read(temp.path().join("новое.txt")).unwrap(),
            b"source"
        );
    }
}
