//! Native ArtCraft CLI discovery and typed commands. No Python runtime.
mod bridge;
mod locator;
mod process;

pub use bridge::{CraftBridge, CraftOperation, CraftResult};
pub use locator::{find_cli, EngineLocator, EngineRelease, Installation, ENGINES};
pub use process::{execute_cli, CliOutput, CraftRunner, InstalledRunner};
