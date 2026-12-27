use std::path::{Path, PathBuf};

use multifora_core::{
    formats::{
        file_dialog_filter, known_extensions, matches_format, route, route_for_path,
        suffix_for_format, supports_image_quality, Category, CompressionKind, Engine, FileType,
        Format, RouteOperation,
    },
    merge::{plan_merge, FileStamp, MergeFormat},
    queue::{resolve_selection, QueueEntry, QueueId},
    rename::{validate_windows_name, WindowsNameError},
};

// Проверяет доступность маршрутов для всех заявленных категорий, исходных и целевых форматов.
#[test]
fn every_category_source_and_target_is_wired() {
    let known = known_extensions();
    for category in Category::ALL {
        let mut offered = std::collections::HashSet::new();
        for &source in category.sources() {
            let targets = category.compatible_targets(source);
            assert!(!targets.is_empty(), "{category:?}: {source:?}");
            for ext in source.extensions() {
                assert!(known.contains(ext));
                let name = format!("input{ext}");
                for &target in &targets {
                    assert!(known.contains(target.suffix()));
                    assert!(route_for_path(Path::new(&name), target, Some(category)).is_some());
                }
            }
            offered.extend(targets);
        }
        assert_eq!(offered, category.targets().iter().copied().collect());
    }
}

// Проверяет общие форматы и распознавание их псевдонимов.
#[test]
fn shared_formats_and_aliases() {
    use Category::*;
    use Engine::*;
    use Format::*;
    for (category, engine) in [(Spreadsheet, GridCraft), (Document, WordCraft)] {
        assert_eq!(
            route_for_path(Path::new("input.HTM"), Pdf, Some(category))
                .unwrap()
                .engine,
            engine
        );
    }
    assert_eq!(route(Html, Pdf, None).unwrap().engine, WordCraft);
    assert_eq!(route(Html, Xlsx, None).unwrap().engine, GridCraft);
    assert_eq!(
        route_for_path(Path::new("input.PDF"), Docx, Some(Document))
            .unwrap()
            .engine,
        PdfCraft
    );
    assert_eq!(
        route(Pdf, Svg, Some(Document)).unwrap().operation,
        RouteOperation::RenderPages
    );
    assert!(route(Jpg, Jpeg, Some(Image)).is_none());
    assert!(route(Jpeg, Jpg, None).is_none());
    assert!(route_for_path(Path::new("input.json"), Xlsx, Some(Spreadsheet)).is_none());
    assert_eq!(suffix_for_format(" TIFF "), ".tiff");
    assert_eq!(suffix_for_format("tiff"), "");
    assert!(matches_format(Path::new("image.JFIF"), "JPEG"));
    assert!(!matches_format(Path::new("image.JFIF"), "JPG"));
    assert_eq!(Format::from_path(Path::new("..jpg")), None);
    assert_eq!(Format::from_path(Path::new("a.pdf/")), None);
}

// Проверяет исключение форматов, доступных только в очереди, из маршрутов конвертации.
#[test]
fn queue_only_formats_are_not_conversion_routes() {
    use Category::*;
    use FileType as Ty;
    use Format::*;
    for (path, ty, category, target) in [
        ("input.psd", Ty::Image, Image, Png),
        ("input.ppsx", Ty::Presentation, Presentation, Pdf),
        ("input.xlsb", Ty::Spreadsheet, Spreadsheet, Xlsx),
        ("input.xml", Ty::Document, Document, Docx),
    ] {
        assert_eq!(FileType::from_path(Path::new(path), true), ty);
        assert!(route_for_path(Path::new(path), target, Some(category)).is_none());
    }
    assert_eq!(FileType::from_path(Path::new("a.html"), true), Ty::Document);
    assert_eq!(FileType::from_path(Path::new("a.pdf"), false), Ty::Folder);
    assert_eq!(FileType::from_path(Path::new("a.rar"), true), Ty::Archive);
    assert_eq!(FileType::from_path(Path::new("a"), true), Ty::Other);
    assert!(file_dialog_filter().contains("*.psd"));
}

// Проверяет параметры маршрутов векторной конвертации и растеризации страниц.
#[test]
fn vector_and_page_render_contracts() {
    use Category::*;
    use Engine::*;
    use Format::*;
    assert_eq!(
        Image.compatible_targets(Svg),
        vec![Jpg, Jpeg, Png, Webp, Bmp, Tiff, Gif, Ico, Pdf, Svgz, Ai, Eps, Dxf, Emf, Wmf]
    );
    for format in [Svgz, Ai, Eps, Dxf, Emf, Wmf] {
        assert_eq!(route(format, Svg, Some(Image)).unwrap().engine, VectorCraft);
    }
    for target in [Svg, Ai, Eps, Dxf] {
        assert!(route(Png, target, Some(Image)).is_none());
    }
    assert_eq!(
        route(Ppt, Png, Some(Presentation)).unwrap().operation,
        RouteOperation::RenderPages
    );
    assert_eq!(
        route(Pdf, Txt, None).unwrap().operation,
        RouteOperation::Text
    );
}

#[test]
fn ico_is_an_image_conversion_source_and_target() {
    use Format::*;

    let image = Category::Image;
    let icon = Path::new("input.ICO");
    assert_eq!(Format::from_path(icon), Some(Ico));
    assert_eq!(FileType::from_path(icon, true), FileType::Image);
    let outputs = vec![Jpg, Jpeg, Png, Webp, Bmp, Tiff, Gif, Pdf];
    assert_eq!(image.compatible_targets(Ico), outputs);
    for target in outputs {
        assert_eq!(
            route_for_path(icon, target, Some(image)).unwrap().engine,
            Engine::PhotoCraft
        );
    }
    for source in [Jpg, Jpeg, Png, Webp, Bmp, Tiff, Gif, Heic, Heif, Svg] {
        assert_eq!(
            route(source, Ico, Some(image)).unwrap().engine,
            Engine::PhotoCraft
        );
    }
    assert!(!CompressionKind::Image.supports(icon));
}

// Проверяет точный перечень расширений, поддерживаемых сжатием.
#[test]
fn compression_uses_exact_supported_extensions() {
    for name in ["first.jpe", "second.tif", "a.JFIF", "a.webp", "a.png"] {
        assert!(CompressionKind::Image.supports(Path::new(name)));
    }
    for name in ["a.svg", "a.gif", "a.bmp", "a.pdf", "a.pptx"] {
        assert!(!CompressionKind::Image.supports(Path::new(name)));
    }
    assert!(CompressionKind::Pdf.supports(Path::new("a.PDF")));
    assert!(supports_image_quality(Path::new("a.jpe")));
    assert!(!supports_image_quality(Path::new("a.tif")));
}

// Проверяет сохранение порядка и признаков версии исходников в плане объединения.
#[test]
fn merge_keeps_order_and_stamps() {
    use MergeFormat::*;
    let stamps = [
        FileStamp {
            device: 0,
            inode: 1,
            size: 2,
            modified_ns: 3,
        },
        FileStamp {
            device: 0,
            inode: 2,
            size: 3,
            modified_ns: 4,
        },
    ];
    let paths = [PathBuf::from("a.docx"), PathBuf::from("b.docx")];
    let whole = plan_merge(&paths, &[], &stamps).unwrap();
    assert_eq!(whole.output_formats, vec![Docx, Pdf]);
    let order = [(1, 0), (0, 0)];
    let pages = plan_merge(&paths, &order, &stamps).unwrap();
    assert_eq!(pages.paths, paths);
    assert_eq!(pages.output_formats, vec![Pdf]);
    let request = pages.request(PathBuf::from("out.PDF")).unwrap();
    assert_eq!(request.page_order, order);
    assert_eq!(request.source_stamps, stamps);
    assert!(pages.request(PathBuf::from("out.docx")).is_err());
    assert!(whole.request(PathBuf::from("out.txt")).is_err());
    let mixed = [PathBuf::from("a.PDF"), PathBuf::from("b.docx")];
    assert_eq!(
        plan_merge(&mixed, &[], &[]).unwrap().output_formats,
        vec![Pdf]
    );
    assert!(plan_merge(&paths[..1], &[], &[]).is_none());
    assert!(plan_merge(&[PathBuf::from("a.txt"), paths[0].clone()], &[], &[]).is_none());
}

fn row(id: u64, checked: bool, is_file: bool, visible: bool) -> QueueEntry {
    QueueEntry {
        id: QueueId(id),
        is_file,
        checked,
        visible,
    }
}

// Проверяет, что скрытые отмеченные элементы не приводят к запуску операции для всех видимых.
#[test]
fn hidden_checkmarks_do_not_fall_back_to_all_visible() {
    let rows = [
        row(2, false, true, true),
        row(1, true, true, false),
        row(3, false, false, true),
    ];
    assert_eq!(resolve_selection(rows, false), (vec![], 1));
    assert_eq!(resolve_selection(rows, true), (vec![], 1));
}

// Проверяет независимость порядка отображения и фильтра по каталогам.
#[test]
fn visible_order_and_folder_filter_are_independent() {
    let rows = [
        row(3, false, true, true),
        row(2, false, false, true),
        row(1, false, true, true),
    ];
    assert_eq!(
        resolve_selection(rows, false),
        (vec![QueueId(3), QueueId(2), QueueId(1)], 0)
    );
    assert_eq!(
        resolve_selection(rows, true),
        (vec![QueueId(3), QueueId(1)], 0)
    );
    let checked = [
        row(3, false, true, true),
        row(1, true, true, true),
        row(2, true, false, true),
    ];
    assert_eq!(
        resolve_selection(checked, false),
        (vec![QueueId(1), QueueId(2)], 0)
    );
    assert_eq!(resolve_selection(checked, true), (vec![QueueId(1)], 0));
    let folder_only = [row(1, false, true, true), row(2, true, false, true)];
    assert_eq!(resolve_selection(folder_only, true), (vec![], 0));
}

// Проверяет допустимость имён файлов по правилам Windows.
#[test]
fn windows_filename_validation() {
    use WindowsNameError::*;
    for name in ["", ".", ".."] {
        assert_eq!(validate_windows_name(name), Err(EmptyOrSpecial));
    }
    for name in ["a/b", "a\\b", "a:b", "a?b", "a\0b", "a\nb"] {
        assert_eq!(validate_windows_name(name), Err(ForbiddenCharacter));
    }
    for name in ["file.", "file "] {
        assert_eq!(validate_windows_name(name), Err(TrailingSpaceOrDot));
    }
    for name in ["CON.txt", "aux", "com1.pdf", "LPT9.txt", "NUL .txt"] {
        assert_eq!(validate_windows_name(name), Err(Reserved));
    }
    assert_eq!(validate_windows_name(&"a".repeat(256)), Err(TooLong));
    assert!(validate_windows_name(&"я".repeat(255)).is_ok());
    assert!(validate_windows_name("CONSOLE.txt").is_ok());
    assert!(validate_windows_name("Фото_001.jpg").is_ok());
}
