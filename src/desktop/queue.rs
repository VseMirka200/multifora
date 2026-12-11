use multifora::formats::{self, Family};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(super) const CATEGORIES: &[&str] = &[
    "Все типы",
    "Документы",
    "Презентации",
    "Таблицы",
    "Изображения",
    "Другие",
];

pub(super) fn visible(files: &[PathBuf], search: &str, category: usize) -> Vec<usize> {
    let search = search.trim().to_lowercase();
    files
        .iter()
        .enumerate()
        .filter_map(|(index, path)| {
            let matches = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .contains(&search);
            (matches && (category == 0 || category == file_category(path))).then_some(index)
        })
        .collect()
}

fn file_category(path: &Path) -> usize {
    if let Some(format) = formats::for_path(path)
        && let Some(index) = [
            Family::Document,
            Family::Presentation,
            Family::Spreadsheet,
            Family::Image,
        ]
        .iter()
        .position(|&family| formats::targets(format, Some(family)).next().is_some())
    {
        return index + 1;
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "tex" | "xml" => 1,
        "odp" | "pot" | "potx" | "pps" | "ppsx" => 2,
        "json" | "xlsb" => 3,
        "avif" | "exr" | "ico" | "jp2" | "jxl" | "psd" | "tga" | "xcf" => 4,
        _ => 5,
    }
}

pub(super) fn active(
    files: &[PathBuf],
    visible: &[usize],
    marked: &BTreeSet<PathBuf>,
) -> Vec<PathBuf> {
    visible
        .iter()
        .map(|&index| &files[index])
        .filter(|path| marked.is_empty() || marked.contains(*path))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtering_excludes_hidden_selections() {
        let files =
            ["A/Фото.PNG", "B/фото.docx", "B/Данные.csv", "B/список.zip"].map(PathBuf::from);
        assert_eq!(visible(&files, "ФОТО", 0), vec![0, 1]);
        let documents = visible(&files, "", 1);
        let marks = BTreeSet::from([files[0].clone()]);
        assert!(active(&files, &documents, &marks).is_empty());
        assert_eq!(
            active(&files, &documents, &BTreeSet::new()),
            vec![files[1].clone()]
        );
        assert_eq!(visible(&files, "", 3), vec![2]);
        assert_eq!(visible(&files, "", 5), vec![3]);
    }
}
