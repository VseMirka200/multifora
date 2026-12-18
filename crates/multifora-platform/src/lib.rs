//! Системные интеграции, публикация файлов и транзакции переименования.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod craft;
pub mod filesystem;
pub mod ipc;
pub mod profile;
#[cfg(windows)]
pub mod shell;
pub mod updates;
pub mod worker;

pub use filesystem::{metadata, paths, rename};
pub use profile::{backup as profile_backup, journal, settings_store};

mod version;
