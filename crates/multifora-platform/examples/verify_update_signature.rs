//! Проверка подписанного артефакта стабильного выпуска.

use multifora_platform::updates::verify_release_signature;
use std::{io, path::PathBuf};

fn main() -> io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Укажите путь к установщику"))?;
    verify_release_signature(&path)?;
    println!("Подпись издателя подтверждена: {}", path.display());
    Ok(())
}
