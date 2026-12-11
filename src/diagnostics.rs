use multifora::craft::{Convert, Craft, Folder, MergeFormat, PdfMethod};
use multifora::formats::{Engine, Family};
use multifora::rename;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

pub(super) fn installed(directory: &Path) -> io::Result<()> {
    let mut log = File::create_new(directory.join("smoke.log"))?;
    let workspace = directory.join("fixtures");
    fs::create_dir(&workspace)?;
    let result = check(&workspace, &mut log);
    if let Err(error) = &result {
        writeln!(log, "Ошибка: {error}")?;
    }
    result
}

fn check(workspace: &Path, log: &mut File) -> io::Result<()> {
    super::desktop::run(Vec::new(), true)?;
    writeln!(log, "Нативное окно создано")?;
    let craft = Craft::application()?;
    let exe = std::env::current_exe()?;
    let bundle = exe.parent().unwrap().join("engines/bundled");
    for engine in Engine::ALL {
        let cli = craft
            .installed(engine)?
            .filter(|path| path.starts_with(&bundle))
            .ok_or_else(|| {
                io::Error::other(format!("В установке отсутствует {}", engine.name()))
            })?;
        writeln!(log, "Движок: {}", cli.display())?;
    }
    let source = workspace.join("проверка.txt");
    fs::write(&source, "Multifora release smoke test")?;
    let entries = rename::plan(&[source], &["готово.txt".to_owned()])?;
    let result = rename::execute(&entries, || false, |_| {})?;
    if result.cancelled
        || !result.errors.is_empty()
        || fs::read(&result.actual_paths[0])? != b"Multifora release smoke test"
    {
        return Err(io::Error::other(
            "Проверка переименования завершилась ошибкой",
        ));
    }
    let mut pdfs = Vec::new();
    for name in ["первая", "вторая"] {
        let file = workspace.join(format!("{name}.html"));
        fs::write(&file, "<html><body><p>Multifora</p></body></html>")?;
        craft.convert(
            &file,
            &Convert {
                target: "PDF",
                source: Some("HTML"),
                family: Some(Family::Document),
                folder: &Folder::Beside,
                sample: false,
            },
            &|| false,
            |output| pdfs.push(output.path),
        )?;
    }
    let target = workspace.join("объединённый.pdf");
    let output = craft.merge(&pdfs, &target, MergeFormat::Pdf, &[], &|| false)?;
    let prior = fs::read(&output.path)?;
    let result = craft.compress(
        &output.path,
        &Folder::Beside,
        65,
        PdfMethod::Optimize,
        false,
        &|| false,
    )?;
    if !prior.starts_with(b"%PDF")
        || fs::read(&output.path)? != prior
        || result.after > result.before
    {
        return Err(io::Error::other(
            "Проверка объединения и сжатия PDF завершилась ошибкой",
        ));
    }
    writeln!(
        log,
        "Переименование, конвертация, объединение и сжатие проверены"
    )
}
