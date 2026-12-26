//! Поиск локальных движков ArtCraft и типизированные команды.
mod bridge;
mod document;
mod frames;
mod install;
mod locator;
mod operations;
mod process;
mod releases;

pub use bridge::{CraftBridge, CraftOperation, CraftResult};
pub use document::{validate_docx_package, InvalidDocx};
pub use locator::{find_cli, EngineLocator, EngineRelease, Installation, ENGINES};
pub use process::{execute_cli, CliOutput, CraftRunner, InstalledRunner};

pub use operations::{
    measure_compression, run_craft, run_craft_with_recovery, run_craft_with_source_revisions,
    start_craft,
};

pub use install::{EngineInstaller, InstallingRunner};
pub use releases::fetch_latest_release;

fn invalid_data(message: impl Into<String>) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message.into())
}
