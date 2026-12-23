//! Проверка подписанного артефакта стабильного выпуска.

use multifora_platform::updates::{verify_release_installer, Channel};
use std::{io, path::PathBuf};

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args
        .next()
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Укажите путь к установщику"))?;
    let channel = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("production") => Channel::Production,
        Some("preview") => Channel::Preview,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Укажите канал выпуска",
            ))
        }
    };
    verify_release_installer(&path, channel, env!("CARGO_PKG_VERSION"))?;
    println!("Подпись издателя подтверждена: {}", path.display());
    Ok(())
}
