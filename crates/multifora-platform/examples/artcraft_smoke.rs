//! Проверка официальных Windows-движков из releases.json с доступом к сети.
//! Входные и выходные файлы находятся во временном каталоге.
use std::{fs, io, path::PathBuf, time::Duration};

use multifora_core::{
    files::OperationFile,
    formats::Engine,
    merge::{MergeFormat, MergeRequest},
    operations::OperationRequest,
};
use multifora_platform::{
    craft::{
        execute_cli, run_craft, CraftBridge, CraftOperation, EngineInstaller, EngineLocator,
        InstalledRunner, ENGINES,
    },
    filesystem::ScratchDir,
    metadata::{file_stamp, read_file_item},
    worker::Cancellation,
};

fn pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 14 Tf 10 30 Td ({text}) Tj ET\n");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 240 80] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if !cfg!(windows) {
        return Err("The ArtCraft portable packages are Windows x64 only".into());
    }
    let id = std::env::args()
        .nth(1)
        .ok_or("Pass an ArtCraft engine ID")?;
    let engine = ENGINES
        .into_iter()
        .find(|e| e.id() == id)
        .ok_or("Unknown engine")?;
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scratch = ScratchDir::new(&std::env::temp_dir())?;
    let cache = scratch.path().join("engines");
    let locator = EngineLocator::new(project.join("engines"), cache)?;
    let installer = EngineInstaller::new(locator.clone(), project.join("licenses/craft"))?;
    let cancel = Cancellation::default();
    let cli = installer.ensure(engine, &cancel, &mut |status| println!("{status}"))?;
    let version = locator
        .release(engine)
        .version(engine)
        .ok_or("Invalid manifest")?;
    let output = execute_cli(
        &cli,
        &["--version".into()],
        Duration::from_secs(30),
        &cancel,
    )?;
    let report = format!("{}\n{}", output.stdout, output.stderr);
    if !report
        .lines()
        .any(|line| line.starts_with(&format!("{}-cli {version}", engine.id())))
    {
        return Err(format!("Unexpected engine version: {report}").into());
    }
    println!("{} {version}: verified official CLI", engine.id());
    let mut bridge = CraftBridge::new(InstalledRunner { locator });
    let root = scratch.path().join("files");
    fs::create_dir(&root)?;
    let assert_magic = |path: &std::path::Path, magic: &[u8]| -> io::Result<()> {
        if fs::read(path)?.starts_with(magic) {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "Invalid result: {}",
                path.display()
            )))
        }
    };
    match engine {
        Engine::PdfCraft => {
            let first = root.join("first.pdf");
            let second = root.join("second.pdf");
            let originals = [pdf("FIRST"), pdf("SECOND")];
            fs::write(&first, &originals[0])?;
            fs::write(&second, &originals[1])?;
            let merged = root.join("merged.pdf");
            let req = OperationRequest::Merge(MergeRequest {
                output_format: MergeFormat::Pdf,
                output_path: merged.clone(),
                page_order: vec![(1, 0), (0, 0)],
                source_stamps: vec![file_stamp(&first)?, file_stamp(&second)?],
            });
            let files = [
                OperationFile::from(&read_file_item(&first, false)?),
                OperationFile::from(&read_file_item(&second, false)?),
            ];
            let result = run_craft(&mut bridge, &req, &files, &cancel, &mut |event| {
                println!("{event:?}")
            });
            if !result.errors.is_empty() || result.cancelled {
                return Err("PDF merge failed".into());
            }
            assert_magic(&merged, b"%PDF")?;
            if bridge.page_count(engine, &merged, &cancel)? != 2 {
                return Err("Incorrect merged page count".into());
            }
            let extracted = root.join("text.txt");
            bridge.produce(
                engine,
                CraftOperation::Text { input: &merged },
                &extracted,
                &cancel,
            )?;
            let text = fs::read_to_string(extracted)?;
            if !text
                .find("SECOND")
                .zip(text.find("FIRST"))
                .is_some_and(|(a, b)| a < b)
            {
                return Err(format!("Unexpected page order: {text}").into());
            }
            if fs::read(first)? != originals[0] || fs::read(second)? != originals[1] {
                return Err("Source PDFs modified".into());
            }
        }
        Engine::WordCraft => {
            let input = root.join("input.txt");
            let output = root.join("output.docx");
            fs::write(&input, "Multifora official WordCraft smoke")?;
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &input },
                &output,
                &cancel,
            )?;
            assert_magic(&output, b"PK")?;
            let pdf = root.join("output.pdf");
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &output },
                &pdf,
                &cancel,
            )?;
            assert_magic(&pdf, b"%PDF")?;
        }
        Engine::DeckCraft => {
            let output = root.join("sample.pptx");
            bridge.produce(engine, CraftOperation::Sample, &output, &cancel)?;
            assert_magic(&output, b"PK")?;
            let image = root.join("slide.png");
            bridge.produce(
                engine,
                CraftOperation::Render {
                    input: &output,
                    page: 0,
                    dpi: 144,
                },
                &image,
                &cancel,
            )?;
            assert_magic(&image, b"\x89PNG")?;
        }
        Engine::GridCraft => {
            let input = root.join("input.csv");
            let output = root.join("output.xlsx");
            fs::write(&input, b"A,B\n1,2\n")?;
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &input },
                &output,
                &cancel,
            )?;
            assert_magic(&output, b"PK")?;
        }
        Engine::PhotoCraft => {
            let input = root.join("input.jpg");
            let output = root.join("output.png");
            fs::write(&input, include_bytes!("../tests/fixtures/photo.jpg"))?;
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &input },
                &output,
                &cancel,
            )?;
            assert_magic(&output, b"\x89PNG")?;

            let small_icon = root.join("small.ico");
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &output },
                &small_icon,
                &cancel,
            )?;
            assert_magic(&small_icon, b"\x00\x00\x01\x00\x01\x00\x10\x09")?;

            let vector = root.join("large.svg");
            fs::write(
                &vector,
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="320"><rect width="640" height="320" fill="red"/></svg>"#,
            )?;
            let icon = root.join("large.ico");
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &vector },
                &icon,
                &cancel,
            )?;
            assert_magic(&icon, b"\x00\x00\x01\x00\x01\x00\x00\x80")?;

            let restored = root.join("restored.png");
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &icon },
                &restored,
                &cancel,
            )?;
            assert_magic(&restored, b"\x89PNG")?;
        }
        Engine::VectorCraft => {
            let input = root.join("input.svg");
            let output = root.join("output.png");
            fs::write(
                &input,
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="72" height="72"><rect width="72" height="72" fill="red"/></svg>"#,
            )?;
            bridge.produce(
                engine,
                CraftOperation::Convert { input: &input },
                &output,
                &cancel,
            )?;
            assert_magic(&output, b"\x89PNG")?;
        }
    }
    println!("PASS: {} official binary smoke", engine.id());
    Ok(())
}
