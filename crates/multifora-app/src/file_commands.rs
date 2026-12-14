//! One-item rename is intentionally stricter than batch rename: no automatic
//! conflict suffix and no replacement of existing paths.
use std::io;

use multifora_core::{
    files::OperationFile, operations::OperationResult, queue::QueueId,
    rename::validate_windows_name,
};
use multifora_platform::filesystem::{lexists, move_without_overwriting};

use crate::queue::Queue;

pub fn manual_rename(queue: &mut Queue, id: QueueId, new_name: &str) -> io::Result<Vec<String>> {
    let row = queue
        .row(id)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Элемент не найден"))?;
    let name = new_name.trim();
    validate_windows_name(name)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    if row.item.name == name {
        return Ok(Vec::new());
    }
    let source = OperationFile::from(&row.item);
    let target = source.folder.join(name);
    if lexists(&target)? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Файл с таким именем уже существует",
        ));
    }
    move_without_overwriting(&source.path, &target)?;
    let result = OperationResult {
        updated_files: vec![(source, target)],
        ..Default::default()
    };
    Ok(queue.apply_result(&result, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use multifora_platform::{filesystem::ScratchDir, metadata::read_file_item};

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
