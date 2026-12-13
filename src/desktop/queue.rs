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

pub(super) fn conversion_formats(
    files: &[PathBuf],
    family: Option<Family>,
    source: Option<&str>,
) -> (Vec<&'static str>, Vec<&'static str>) {
    let sources: BTreeSet<_> = files
        .iter()
        .filter_map(|path| formats::for_path(path))
        .filter(|format| formats::targets(format, family).next().is_some())
        .collect();
    let targets: BTreeSet<_> = sources
        .iter()
        .copied()
        .filter(|format| source.is_none_or(|selected| selected == *format))
        .flat_map(|format| formats::targets(format, family))
        .collect();
    (sources.into_iter().collect(), targets.into_iter().collect())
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

    #[test]
    fn format_choices_match_the_family_and_selected_source() {
        let files = ["Фото.png", "презентация.pptx", "документ.pdf"].map(PathBuf::from);
        let (sources, targets) = conversion_formats(&files, None, Some("PPTX"));
        assert_eq!(sources, ["PDF", "PNG", "PPTX"]);
        assert_eq!(targets, ["JPEG", "JPG", "PDF", "PNG"]);
        let (sources, targets) = conversion_formats(&files, Some(Family::Document), None);
        assert_eq!(sources, ["PDF"]);
        assert!(targets.contains(&"SVG"));
        assert!(!targets.contains(&"PDF"));
    }
}
