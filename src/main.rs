#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use multifora::craft::Craft;
use multifora::formats::Engine;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod diagnostics;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[OsString]) -> io::Result<()> {
    match args.first().and_then(|arg| arg.to_str()) {
        Some("--version") => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--install-engine") => {
            let names = &args[1..];
            let engines = if names.is_empty() || (names.len() == 1 && names[0] == "all") {
                Engine::ALL.to_vec()
            } else {
                names
                    .iter()
                    .map(|name| {
                        Engine::ALL
                            .into_iter()
                            .find(|candidate| name == candidate.name())
                            .ok_or_else(|| {
                                io::Error::other(format!(
                                    "Неизвестный движок «{}»",
                                    name.to_string_lossy()
                                ))
                            })
                    })
                    .collect::<io::Result<Vec<_>>>()?
            };
            let craft = Craft::application()?;
            for engine in engines {
                println!("{}", craft.ensure(engine, &|| false)?.display());
            }
            Ok(())
        }
        Some("--bundle-engines") => {
            let directory = args
                .get(1)
                .ok_or_else(|| io::Error::other("Укажите папку комплекта движков"))?;
            Craft::application()?.bundle(Path::new(directory), &|| false)
        }
        #[cfg(windows)]
        Some("--release-smoke-test") => {
            let directory = args
                .get(1)
                .ok_or_else(|| io::Error::other("Укажите папку диагностики"))?;
            diagnostics::installed(Path::new(directory))
        }
        _ => launch(args),
    }
}

#[cfg(windows)]
fn launch(args: &[OsString]) -> io::Result<()> {
    let smoke = args.first().is_some_and(|arg| arg == "--smoke-test");
    let paths = if smoke {
        Vec::new()
    } else {
        args.iter().map(PathBuf::from).collect()
    };
    desktop::run(paths, smoke).inspect_err(|error| {
        if !smoke {
            desktop::startup_error(error);
        }
    })
}

#[cfg(not(windows))]
fn launch(_args: &[OsString]) -> io::Result<()> {
    Err(io::Error::other(
        "Графическое приложение доступно в Windows",
    ))
}
