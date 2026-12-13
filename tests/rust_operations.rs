use chrono::NaiveDate;
use multifora::craft::{
    Convert, Craft, ExportProgress, Folder, MergeFormat, PdfMethod, file_revision,
};
use multifora::formats::{self, Engine, Family, Route};
use multifora::rename::{self, Rule, Template};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

struct Fixtures(PathBuf);

impl Fixtures {
    fn new() -> Self {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("build")
            .join(uuid::Uuid::new_v4().simple().to_string());
        fs::create_dir_all(&directory).unwrap();
        Self(directory)
    }

    fn file(&self, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, data).unwrap();
        file
    }
}

impl Drop for Fixtures {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn route_resolves_aliases_and_html_ambiguity() {
    assert_eq!(formats::for_path("Фото.JFIF".as_ref()), Some("JPEG"));
    assert_eq!(formats::extension("TIFF"), Some("tiff"));
    assert_eq!(
        formats::route("html", "pdf", None),
        Some(Route::Convert(Engine::Word))
    );
    assert_eq!(
        formats::route("html", "pdf", Some(Family::Spreadsheet)),
        Some(Route::Convert(Engine::Grid))
    );
    assert_eq!(
        formats::route("pdf", "svg", Some(Family::Document)),
        Some(Route::Pages(Engine::Vector))
    );
    assert_eq!(
        formats::route("pdf", "webp", None),
        Some(Route::Pages(Engine::Pdf))
    );
    assert_eq!(
        formats::route("PPTX", "PNG", None),
        Some(Route::Pages(Engine::Deck))
    );
    assert_eq!(formats::route("jpeg", "jpg", None), None);
}

#[test]
fn rename_swaps_copies_and_rolls_back_on_cancellation() {
    let fixture = Fixtures::new();
    let a = fixture.file("первый файл.txt", "a");
    let b = fixture.file("второй файл.txt", "b");
    let names = ["второй файл.txt".to_owned(), "первый файл.txt".to_owned()];
    let paths = [a.clone(), b.clone()];
    let entries = rename::plan(&paths, &names).unwrap();
    let cancel = Cell::new(false);
    let result = rename::execute(&entries, || cancel.get(), |_| cancel.set(true)).unwrap();
    assert!(result.cancelled);
    assert!(result.errors.is_empty());
    assert_eq!(result.completed, vec![false, false]);
    assert_eq!(fs::read_to_string(&a).unwrap(), "a");
    assert_eq!(fs::read_to_string(&b).unwrap(), "b");
    let result = rename::execute(&entries, || false, |_| {}).unwrap();
    assert!(result.errors.is_empty());
    assert_eq!(result.completed, vec![true, true]);
    assert_eq!(fs::read_to_string(&a).unwrap(), "b");
    assert_eq!(fs::read_to_string(&b).unwrap(), "a");
}

#[test]
fn collisions_are_numbered_and_a_late_conflict_does_not_overwrite() {
    let fixture = Fixtures::new();
    let source = fixture.file("вход.txt", "original");
    fixture.file("выход.txt", "occupied");
    let entries = rename::plan(std::slice::from_ref(&source), &["выход.txt".to_owned()]).unwrap();
    assert_eq!(entries[0].destination().file_name().unwrap(), "выход_1.txt");
    let competitor = fixture.file("выход_1.txt", "created after preview");
    let result = rename::execute(&entries, || false, |_| {}).unwrap();
    assert_eq!(result.errors.len(), 1);
    assert_eq!(fs::read_to_string(&source).unwrap(), "original");
    assert_eq!(
        fs::read_to_string(competitor).unwrap(),
        "created after preview"
    );
}

#[test]
fn mask_uses_metadata_and_numbering_and_keeps_extension_once() {
    let template =
        Template::parse("{parent}_{date:compact}_{num:start=5,step=2,04d}_{name:lower}.{ext}")
            .unwrap();
    assert_eq!(template.metadata_fields().collect::<Vec<_>>(), ["parent"]);
    let rule = Rule::Template(template);
    let metadata = BTreeMap::from([("parent".to_owned(), "Фото".to_owned())]);
    let today = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
    assert_eq!(
        rule.render("СНИМОК.JPG", 2, today, &metadata).unwrap(),
        "Фото_20261211_0009_снимок.JPG"
    );
    for invalid in ["NUL.txt", "COM¹.txt", "a.", "a/b", "a:b", ".."] {
        assert!(rename::validate_name(invalid).is_err());
    }
    assert!(Template::parse("{name!r}").is_err());
}

#[test]
fn multi_frame_compression_preserves_input_without_starting_cli() {
    let fixture = Fixtures::new();
    let apng = b"\x89PNG\r\n\x1a\n\0\0\0\x08acTL\0\0\0\x02\0\0\0\0\0\0\0\0";
    let source = fixture.file("анимация.png", apng);
    let craft = Craft::new(
        fixture.0.join("missing-engines"),
        fixture.0.join("missing-cache"),
    );
    let result = craft
        .compress(&source, &Folder::Beside, 65, PdfMethod::Auto, true, &|| {
            false
        })
        .unwrap();
    assert!(result.output.is_none());
    assert_eq!(result.before, result.after);
    assert_eq!(fs::read(source).unwrap(), apng);
    assert!(!fixture.0.join("missing-cache").exists());
}

#[test]
fn merging_selected_pages_stops_when_a_source_changed_after_preview() {
    let fixture = Fixtures::new();
    let source = fixture.file("исходный.pdf", "PDF fixture");
    let revisions = [file_revision(&source).unwrap()];
    fs::write(&source, "Different content with a different size").unwrap();
    let craft = Craft::new(fixture.0.join("engines"), fixture.0.join("cache"));
    let output = fixture.0.join("итог.pdf");
    let error = craft
        .merge_with_revisions(
            &[source],
            &output,
            MergeFormat::Pdf,
            &[(0, 0), (0, 1)],
            Some(&revisions),
            &|| false,
        )
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(!output.exists());
    assert!(!fixture.0.join("cache").exists());
}

#[test]
fn metadata_reads_dimensions_and_exif_without_decoding_pixels() {
    let fixture = Fixtures::new();
    let png = fixture.0.join("Фото.png");
    image::RgbImage::new(17, 8).save(&png).unwrap();
    let template = Template::parse("{width}x{height}_{exif_date}_{name}").unwrap();
    let fields = rename::metadata::for_template(&png, &template).unwrap();
    assert_eq!(fields["width"], "17");
    assert_eq!(fields["height"], "8");
    assert!(!fields.contains_key("exif_date"));

    // TIFF с одним полем DateTime, где ASCII-строка начинается сразу после каталога IFD.
    let mut tiff = b"II\x2a\0\x08\0\0\0\x01\0\x32\x01\x02\0\x14\0\0\0\x1a\0\0\0\0\0\0\0".to_vec();
    tiff.extend_from_slice(b"2024:07:03 08:09:10\0");
    let tiff = fixture.file("Дата.tiff", tiff);
    let fields = rename::metadata::for_template(&tiff, &template).unwrap();
    assert_eq!(fields["exif_date"], "2024-07-03");
}

#[test]
#[ignore = "требует локальных WordCraft и PdfCraft из манифеста"]
fn craft_smoke_with_real_windows_engines() {
    let fixture = Fixtures::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("engines");
    let craft = Craft::new(root, fixture.0.join("empty-cache"));
    for engine in [Engine::Word, Engine::Pdf] {
        assert!(
            craft.installed(engine).unwrap().is_some(),
            "Отсутствует {}",
            engine.name()
        );
    }
    let first = fixture.file(
        "первый.html",
        "<html><body><p>First document</p></body></html>",
    );
    let second = fixture.file(
        "второй.html",
        "<html><body><p>Second document</p></body></html>",
    );
    let mut pdfs = Vec::new();
    for source in [&first, &second] {
        craft
            .convert(
                source,
                &Convert {
                    target: "PDF",
                    source: Some("HTML"),
                    family: Some(Family::Document),
                    folder: &Folder::Beside,
                    sample: false,
                },
                &|| false,
                |output| pdfs.push(output.path),
            )
            .unwrap();
    }
    assert_eq!(pdfs.len(), 2);
    for pdf in &pdfs {
        assert!(fs::read(pdf).unwrap().starts_with(b"%PDF"));
    }

    let merged = fixture.0.join("объединённый.pdf");
    let result = craft
        .merge(&pdfs, &merged, MergeFormat::Pdf, &[(1, 0), (0, 0)], &|| {
            false
        })
        .unwrap();
    assert_eq!(result.path, merged);
    assert_eq!(
        craft.page_count(Engine::Pdf, &merged, &|| false).unwrap(),
        2
    );
    let original = fs::read(&merged).unwrap();
    let preview = craft
        .preview_page(&merged, 1, &fixture.0, &|| false)
        .unwrap();
    assert_eq!(preview.pages, 2);
    assert!(preview.image.width() > 0 && preview.image.height() > 0);
    let mut thumbnail_pages = Vec::new();
    craft
        .visit_thumbnails(&merged, &fixture.0, &|| false, |page, image| {
            assert!(image.width() <= 72 && image.height() <= 88);
            thumbnail_pages.push(page);
            Ok(())
        })
        .unwrap();
    assert_eq!(thumbnail_pages, vec![0, 1]);
    let cancel_thumbnails = Cell::new(false);
    let interrupted = craft.visit_thumbnails(
        &merged,
        &fixture.0,
        &|| cancel_thumbnails.get(),
        |page, _| {
            assert_eq!(page, 0);
            cancel_thumbnails.set(true);
            Ok(())
        },
    );
    assert_eq!(interrupted.unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert_eq!(fs::read(&merged).unwrap(), original);
    let mut docx = None;
    craft
        .convert(
            &first,
            &Convert {
                target: "DOCX",
                source: Some("HTML"),
                family: Some(Family::Document),
                folder: &Folder::Beside,
                sample: false,
            },
            &|| false,
            |output| docx = Some(output.path),
        )
        .unwrap();
    let docx = docx.unwrap();
    let original_docx = fs::read(&docx).unwrap();
    let mut pages = Vec::new();
    craft
        .visit_thumbnails(&docx, &fixture.0, &|| false, |page, _| {
            pages.push(page);
            Ok(())
        })
        .unwrap();
    assert_eq!(pages, [0]);
    assert_eq!(fs::read(&docx).unwrap(), original_docx);
    let export = Convert {
        target: "PNG",
        source: Some("PDF"),
        family: Some(Family::Document),
        folder: &Folder::Beside,
        sample: false,
    };
    let mut progress = ExportProgress::default();
    let cancelled = Cell::new(false);
    let mut pages = Vec::new();
    let error = craft
        .resume_conversion(
            &merged,
            &export,
            &mut progress,
            &|| cancelled.get(),
            |output| {
                pages.push(output.path);
                cancelled.set(true);
            },
        )
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
    assert_eq!(pages.len(), 1);
    cancelled.set(false);
    craft
        .resume_conversion(
            &merged,
            &export,
            &mut progress,
            &|| cancelled.get(),
            |output| {
                pages.push(output.path);
            },
        )
        .unwrap();
    assert_eq!(pages.len(), 2);
    assert!(pages[0].ends_with("объединённый_0001.png"));
    assert!(pages[1].ends_with("объединённый_0002.png"));

    let mut text = None;
    craft
        .convert(
            &merged,
            &Convert {
                target: "TXT",
                source: Some("PDF"),
                family: Some(Family::Document),
                folder: &Folder::Beside,
                sample: false,
            },
            &|| false,
            |output| text = Some(output.path),
        )
        .unwrap();
    let text = fs::read_to_string(text.unwrap()).unwrap();
    assert!(
        text.contains("Second document") && text.contains("First document"),
        "{text}"
    );

    let compressed = craft
        .compress(
            &merged,
            &Folder::Beside,
            65,
            PdfMethod::Optimize,
            false,
            &|| false,
        )
        .unwrap();
    assert_eq!(fs::read(&merged).unwrap(), original);
    assert!(compressed.after <= compressed.before);
    assert!(first.is_file() && second.is_file());
}

#[test]
#[ignore = "требует локальных DeckCraft, GridCraft, VectorCraft и PhotoCraft"]
fn remaining_craft_engines_use_real_windows_cli() {
    let fixture = Fixtures::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("engines");
    let craft = Craft::new(root, fixture.0.join("empty-cache"));
    let deck = craft
        .installed(Engine::Deck)
        .unwrap()
        .expect("Отсутствует DeckCraft");
    for engine in [Engine::Grid, Engine::Vector, Engine::Photo] {
        assert!(
            craft.installed(engine).unwrap().is_some(),
            "Отсутствует {}",
            engine.name()
        );
    }

    let presentation = fixture.0.join("презентация.pptx");
    let deck_report = std::process::Command::new(&deck)
        .current_dir(deck.parent().unwrap())
        .args(["run", "--sample", "--save"])
        .arg(&presentation)
        .output()
        .unwrap();
    assert!(
        deck_report.status.success(),
        "{}",
        String::from_utf8_lossy(&deck_report.stderr)
    );
    let convert = |source: &std::path::Path, target, family| {
        let mut files = Vec::new();
        craft
            .convert(
                source,
                &Convert {
                    target,
                    source: None,
                    family: Some(family),
                    folder: &Folder::Beside,
                    sample: true,
                },
                &|| false,
                |output| files.push(output.path),
            )
            .unwrap();
        assert_eq!(files.len(), 1);
        files.remove(0)
    };
    let slide = convert(&presentation, "PNG", Family::Presentation);
    assert!(fs::read(slide).unwrap().starts_with(b"\x89PNG"));

    let spreadsheet = fixture.file("таблица.csv", "Name,Value\nOne,1\n");
    let xlsx = convert(&spreadsheet, "XLSX", Family::Spreadsheet);
    assert!(fs::read(xlsx).unwrap().starts_with(b"PK"));

    let svg = fixture.file("рисунок.svg", r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#c74"/></svg>"##);
    let png = convert(&svg, "PNG", Family::Image);
    assert!(fs::read(&png).unwrap().starts_with(b"\x89PNG"));
    let jpg = convert(&png, "JPG", Family::Image);
    assert!(fs::read(jpg).unwrap().starts_with(b"\xff\xd8"));
}
