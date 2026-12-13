use multifora_core::{formats::Engine, operations::PdfMethod};
use multifora_platform::{
    craft::{
        execute_cli, CliOutput, CraftBridge, CraftOperation, CraftRunner, EngineLocator, ENGINES,
    },
    filesystem::ScratchDir,
    worker::Cancellation,
};
use serde_json::{json, Value};
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

fn scratch() -> ScratchDir {
    ScratchDir::new(&std::env::temp_dir()).unwrap()
}

fn input(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, "source").unwrap();
    path
}

#[derive(Default)]
struct Recorder {
    calls: Vec<(Engine, Vec<String>)>,
    scripts: Vec<Value>,
    fail: bool,
    cancel: bool,
}

impl CraftRunner for Recorder {
    fn run(
        &mut self,
        engine: Engine,
        args: &[OsString],
        _: Duration,
        cancel: &Cancellation,
    ) -> io::Result<CliOutput> {
        let args = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        self.calls.push((engine, args.clone()));
        if self.fail {
            return Err(io::Error::other("test CLI failure"));
        }
        if self.cancel {
            cancel.cancel();
            return Ok(CliOutput::default());
        }
        let has = |flag: &str| args.iter().any(|a| a == flag);
        let after = |flag: &str| {
            args.iter()
                .position(|a| a == flag)
                .and_then(|i| args.get(i + 1))
        };
        if has("info") {
            return Ok(CliOutput {
                stdout: json!({"pages":3,"slides":[{},{}],"artboards":[{},{}]}).to_string(),
                stderr: String::new(),
            });
        }
        if has("--script") {
            let script: Value =
                serde_json::from_slice(&fs::read(after("--script").unwrap())?).unwrap();
            let last = script.as_array().unwrap().last().unwrap();
            fs::write(last["args"]["path"].as_str().unwrap(), b"pdf result")?;
            self.scripts.push(script);
            return Ok(CliOutput { stdout: json!({"steps":[{},{"result":[{"fonts":[{"name":"ArialMT"},{"name":"Arial-BoldMT"}]}]},{"result":[{"truncated":true,"truncated_pages":[2,3]}]}]}).to_string(), stderr:String::new() });
        }
        if let Some(dir) = after("--out-dir") {
            fs::write(Path::new(dir).join("optimized.pdf"), b"small")?;
            return Ok(CliOutput::default());
        }
        if args.first().is_some_and(|arg| arg == "text") {
            return Ok(CliOutput {
                stdout: "Текст".into(),
                stderr: String::new(),
            });
        }
        let output = after("--out")
            .or_else(|| after("--save"))
            .or_else(|| {
                if let Some(i) = args.iter().position(|a| a == "convert") {
                    args.get(i + 2)
                } else if engine == Engine::DeckCraft {
                    args.last()
                } else {
                    args.get(2)
                }
            })
            .expect("output argument in contract");
        fs::write(output, b"converted")?;
        Ok(CliOutput {
            stdout: json!({"warnings":["one"],"diagnostics":"two"}).to_string(),
            stderr: "warning: engine".into(),
        })
    }
}

#[test]
fn six_engines_and_page_numbering_follow_original_contract() {
    let dir = scratch();
    let source = input(dir.path(), "source.pdf");
    let mut bridge = CraftBridge::new(Recorder::default());
    let cancel = Cancellation::default();
    for (engine, ext) in [
        (Engine::WordCraft, "pdf"),
        (Engine::DeckCraft, "pptx"),
        (Engine::GridCraft, "xlsx"),
        (Engine::PhotoCraft, "png"),
        (Engine::VectorCraft, "svg"),
    ] {
        let dest = dir.path().join(format!("{}.{ext}", engine.id()));
        let result = bridge
            .produce(
                engine,
                CraftOperation::Convert { input: &source },
                &dest,
                &cancel,
            )
            .unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"converted");
        assert_eq!(result.warnings.len(), 3);
        let (_, args) = bridge.runner.calls.last().unwrap();
        if engine == Engine::WordCraft {
            assert_eq!(args.last().unwrap(), "--strict");
        }
        if engine == Engine::VectorCraft {
            assert_eq!(args.first().unwrap(), "--safe-mode");
        }
    }
    for (engine, flag, value) in [
        (Engine::WordCraft, "--page", "2"),
        (Engine::PdfCraft, "--page", "2"),
        (Engine::DeckCraft, "--slide", "1"),
        (Engine::VectorCraft, "--artboard", "1"),
    ] {
        let dest = dir.path().join(format!("{}-render.png", engine.id()));
        bridge
            .produce(
                engine,
                CraftOperation::Render {
                    input: &source,
                    page: 1,
                    dpi: 144,
                },
                &dest,
                &cancel,
            )
            .unwrap();
        let (_, args) = bridge.runner.calls.last().unwrap();
        let position = args.iter().position(|x| x == flag).unwrap();
        assert_eq!(args[position + 1], value);
        let pages = bridge.page_count(engine, &source, &cancel).unwrap();
        assert_eq!(
            pages,
            if matches!(engine, Engine::DeckCraft | Engine::VectorCraft) {
                2
            } else {
                3
            }
        );
    }
}

#[test]
fn pdf_scripts_font_and_compression_preserve_parameters() {
    let dir = scratch();
    let source = input(dir.path(), "source.pdf");
    let cancel = Cancellation::default();
    let mut bridge = CraftBridge::new(Recorder::default());
    let result = bridge
        .produce(
            Engine::PdfCraft,
            CraftOperation::Convert { input: &source },
            &dir.path().join("export.docx"),
            &cancel,
        )
        .unwrap();
    assert_eq!(result.font_family.as_deref(), Some("Arial"));
    assert!(result.warnings.iter().any(|w| w.contains("2, 3")));
    let script = &bridge.runner.scripts[0];
    assert_eq!(script[0]["tool"], "doc_open");
    assert_eq!(script[2]["tool"], "doc_export_office");
    assert_eq!(script[2]["args"]["doc"], 1);
    bridge
        .produce(
            Engine::PdfCraft,
            CraftOperation::CompressPdf {
                input: &source,
                method: PdfMethod::Quality,
            },
            &dir.path().join("quality.pdf"),
            &cancel,
        )
        .unwrap();
    let args = &bridge.runner.scripts[1][1]["args"];
    assert_eq!(args["color"]["compression"], "zip");
    assert_eq!(args["color"]["downsample"], false);
    assert_eq!(args["remove_invalid_links"], false);
    bridge
        .produce(
            Engine::PdfCraft,
            CraftOperation::CompressPdf {
                input: &source,
                method: PdfMethod::Max,
            },
            &dir.path().join("max.pdf"),
            &cancel,
        )
        .unwrap();
    let (_, args) = bridge.runner.calls.last().unwrap();
    assert!(args.windows(2).any(|p| p == ["--ppi", "96"]));
    assert!(args.windows(2).any(|p| p == ["--quality", "45"]));
    bridge
        .produce(
            Engine::PhotoCraft,
            CraftOperation::CompressImage {
                input: &source,
                quality: Some(70),
            },
            &dir.path().join("photo.tiff"),
            &cancel,
        )
        .unwrap();
    let (_, args) = bridge.runner.calls.last().unwrap();
    assert!(args.windows(2).any(|p| p == ["--quality", "70"]));
    assert!(args.windows(2).any(|p| p == ["--tiff-compression", "zip"]));
    assert!(args.iter().any(|a| a == "--tiff-layers"));
}

#[test]
fn merge_extracts_requested_pages_in_order_and_text_is_utf8() {
    let dir = scratch();
    let inputs = vec![
        input(dir.path(), "first.pdf"),
        input(dir.path(), "second.pdf"),
    ];
    let cancel = Cancellation::default();
    let mut bridge = CraftBridge::new(Recorder::default());
    bridge
        .produce(
            Engine::PdfCraft,
            CraftOperation::Merge {
                inputs: &inputs,
                page_order: &[(1, 4), (0, 0)],
            },
            &dir.path().join("merged.pdf"),
            &cancel,
        )
        .unwrap();
    let calls = &bridge.runner.calls;
    assert_eq!(calls[0].1[0], "extract");
    assert!(calls[0].1[1].ends_with("second.pdf"));
    assert_eq!(calls[0].1[3], "5");
    assert!(calls[1].1[1].ends_with("first.pdf"));
    assert_eq!(calls[1].1[3], "1");
    assert_eq!(calls[2].1[0], "combine");
    let dest = dir.path().join("result.txt");
    bridge
        .produce(
            Engine::PdfCraft,
            CraftOperation::Text { input: &inputs[0] },
            &dest,
            &cancel,
        )
        .unwrap();
    assert_eq!(fs::read_to_string(dest).unwrap(), "Текст");
    let result = bridge
        .produce(
            Engine::WordCraft,
            CraftOperation::Merge {
                inputs: &inputs,
                page_order: &[],
            },
            &dir.path().join("merged.docx"),
            &cancel,
        )
        .unwrap();
    assert!(result.warnings[0].contains("колонтитулы"));
    assert!(bridge
        .runner
        .calls
        .last()
        .unwrap()
        .1
        .iter()
        .any(|arg| arg.starts_with("insert.textFromFile=")));
}

#[test]
fn failure_cancel_and_existing_empty_output_never_publish() {
    let dir = scratch();
    let source = input(dir.path(), "source.pdf");
    let dest = dir.path().join("result.png");
    let cancel = Cancellation::default();
    let mut bridge = CraftBridge::new(Recorder {
        fail: true,
        ..Recorder::default()
    });
    assert!(bridge
        .produce(
            Engine::PhotoCraft,
            CraftOperation::Convert { input: &source },
            &dest,
            &cancel
        )
        .is_err());
    assert!(!dest.exists());
    bridge.runner.fail = false;
    bridge.runner.cancel = true;
    let err = bridge
        .produce(
            Engine::PhotoCraft,
            CraftOperation::Convert { input: &source },
            &dest,
            &cancel,
        )
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert!(!dest.exists());
    fs::write(&dest, []).unwrap();
    assert_eq!(
        bridge
            .produce(
                Engine::PhotoCraft,
                CraftOperation::Convert { input: &source },
                &dest,
                &Cancellation::default()
            )
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn locator_prefers_newer_complete_update_over_bundled_then_cache() {
    let dir = scratch();
    let root = dir.path().join("engines");
    let cache = dir.path().join("cache");
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("releases.json"),
        include_str!("../../../engines/releases.json"),
    )
    .unwrap();
    let locator = EngineLocator::new(root.clone(), cache.clone()).unwrap();
    for engine in ENGINES {
        let release = locator.release(engine);
        assert!(release.version(engine).is_some());
        assert_eq!(release.sha256.len(), 64);
    }
    let engine = Engine::PdfCraft;
    let make = |folder: PathBuf| {
        fs::create_dir_all(&folder).unwrap();
        input(&folder, "pdfcraft-cli.exe")
    };
    let cached = make(locator.cached_directory(engine));
    assert_eq!(
        locator.require(engine).unwrap().cli,
        fs::canonicalize(cached).unwrap()
    );
    let bundled = make(
        root.join("bundled/pdfcraft")
            .join(&locator.release(engine).sha256[..24]),
    );
    assert_eq!(
        locator.require(engine).unwrap().cli,
        fs::canonicalize(bundled).unwrap()
    );
    make(cache.join("pdfcraft/releases/0.1.0"));
    let update = make(cache.join("pdfcraft/releases/99.0.0"));
    assert_eq!(
        locator.require(engine).unwrap().cli,
        fs::canonicalize(update).unwrap()
    );
    assert_eq!(
        locator.require(engine).unwrap().version.as_deref(),
        Some("99.0.0")
    );
    make(cache.join("pdfcraft/releases/99.0.0/duplicate"));
    assert!(locator.require(engine).is_err());
}

// A compiled test subprocess, not a replacement engine. Ignored in the
// normal harness; the following test starts it explicitly.
#[test]
#[ignore]
fn child_process_fixture() {
    println!("stdout fixture");
    eprintln!("stderr fixture");
    thread::sleep(Duration::from_millis(300));
}

#[test]
fn real_process_drains_both_pipes_and_times_out() {
    let executable = std::env::current_exe().unwrap();
    let args = [
        "--ignored",
        "--exact",
        "child_process_fixture",
        "--nocapture",
    ]
    .map(OsString::from);
    let output = execute_cli(
        &executable,
        &args,
        Duration::from_secs(10),
        &Cancellation::default(),
    )
    .unwrap();
    assert!(output.stdout.contains("stdout fixture"));
    assert!(output.stderr.contains("stderr fixture"));
    let error = execute_cli(
        &executable,
        &args,
        Duration::from_millis(5),
        &Cancellation::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    let cancel = Cancellation::default();
    let trigger = cancel.clone();
    let thread = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        trigger.cancel();
    });
    let error = execute_cli(&executable, &args, Duration::from_secs(5), &cancel).unwrap_err();
    thread.join().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
}
