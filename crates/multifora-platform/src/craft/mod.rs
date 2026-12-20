//! Поиск локальных движков ArtCraft и типизированные команды.
mod bridge;
mod frames;
mod locator;
mod operations;
mod process;

pub use bridge::{CraftBridge, CraftOperation, CraftResult};
pub use locator::{find_cli, EngineLocator, EngineRelease, Installation, ENGINES};
pub use process::{execute_cli, CliOutput, CraftRunner, InstalledRunner};

pub use operations::{
    measure_compression, run_craft, run_craft_with_recovery, run_craft_with_source_revisions,
    start_craft,
};

mod install;
mod releases;
pub use install::{EngineInstaller, InstallingRunner};
pub use releases::fetch_latest_release;
