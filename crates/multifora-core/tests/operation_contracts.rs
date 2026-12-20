use std::path::{Path, PathBuf};

use multifora_core::{
    files::{natural_sort_key, FileItem, NaturalPart, OperationFile},
    formats::FileType,
    operations::{
        compressed_name, converted_name, ConversionOutputMode, OperationIssue, OperationResult,
        Outcome, RenameRequest,
    },
};

// Проверяет учёт десятичных цифр и полное сопоставление регистра в естественной сортировке.
#[test]
fn natural_sort_uses_decimal_digits_and_full_fold() {
    assert!(natural_sort_key("file2") < natural_sort_key("file10"));
    assert_eq!(natural_sort_key("Straße02"), natural_sort_key("STRASSE٢"));
    assert_eq!(natural_sort_key("file𝟚"), natural_sort_key("file2"));
    assert!(
        natural_sort_key("file99999999999999999999")
            < natural_sort_key("file100000000000000000000")
    );
    assert!(natural_sort_key("2") < natural_sort_key("a"));
}

// Проверяет обработку пустых сегментов и последовательностей нулей в естественной сортировке.
#[test]
fn natural_sort_preserves_empty_segments_and_zero_runs() {
    use NaturalPart::{Number, Text};

    assert_eq!(natural_sort_key(""), vec![Text(String::new())]);
    assert_eq!(
        natural_sort_key("٠0É００7地０"),
        vec![
            Text(String::new()),
            Number(0, String::new()),
            Text("é".into()),
            Number(1, "7".into()),
            Text("地".into()),
            Number(0, String::new()),
            Text(String::new()),
        ]
    );
}

// Проверяет снимки данных о файлах и подписи для интерфейса.
#[test]
fn file_snapshots_and_display_labels() {
    let file = FileItem::from_parts(PathBuf::from("folder/report.PDF"), true, 42);
    assert_eq!(file.name, "report.PDF");
    assert_eq!(file.source_folder(), Path::new("folder"));
    assert_eq!(file.file_type, FileType::Document);
    assert_eq!(file.type_label(), "PDF");
    let snapshot = OperationFile::from(&file);
    assert_eq!(snapshot.path, file.path);
    let folder = FileItem::from_parts(PathBuf::from("folder.ext"), false, 42);
    assert_eq!(folder.source_folder(), Path::new("folder.ext"));
    assert_eq!(folder.size, 0);
    assert_eq!(folder.type_label(), "Папка");
}

// Проверяет сохранение порядка запрошенных путей при повторной операции.
#[test]
fn retry_preserves_requested_path_order() {
    let request = RenameRequest {
        pairs: vec![
            (PathBuf::from("a"), "A".into()),
            (PathBuf::from("b"), "B".into()),
        ],
    };
    let retry = request.for_retry(&[
        PathBuf::from("b"),
        PathBuf::from("missing"),
        PathBuf::from("a"),
    ]);
    assert_eq!(
        retry.pairs,
        vec![
            (PathBuf::from("b"), "B".into()),
            (PathBuf::from("a"), "A".into())
        ]
    );
}

// Проверяет приоритет итоговых состояний и их названия.
#[test]
fn outcome_precedence_and_names() {
    let issue = OperationIssue {
        message: "error".into(),
        path: None,
        name: None,
        explanation: None,
        retryable: None,
        page_export: None,
    };
    let mut result = OperationResult::default();
    assert_eq!(result.outcome(), Outcome::Success);
    result.warnings.push(issue.clone());
    assert_eq!(result.outcome(), Outcome::Warning);
    result.errors.push(issue);
    assert_eq!(result.outcome(), Outcome::Failed);
    result
        .new_files
        .push(FileItem::from_parts(PathBuf::from("x"), true, 1));
    assert_eq!(result.outcome(), Outcome::Partial);
    result.cancelled = true;
    assert_eq!(result.outcome(), Outcome::Cancelled);
    assert_eq!(converted_name("file.tar.gz", ".pdf"), "file.tar.pdf");
    assert_eq!(
        compressed_name("file.tar.gz", "pdf"),
        "file.tar_compressed.pdf"
    );
    assert_eq!(converted_name(".gitignore", ".txt"), ".gitignore.txt");
    assert_eq!(
        ConversionOutputMode::Custom.directory(Path::new("a"), Path::new("")),
        Path::new("a").join("Конвертированные")
    );
}
