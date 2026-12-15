//! Системные интеграции, публикация файлов и транзакции переименования.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod craft;
pub mod filesystem;
pub mod ipc;
pub mod journal;
pub mod metadata;
pub mod paths;
pub mod profile;
pub mod profile_backup;
pub mod rename;
pub mod settings_store;
#[cfg(windows)]
pub mod shell;
pub mod updates;
pub mod worker;

mod native_move;
mod version;
