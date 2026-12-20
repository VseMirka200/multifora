use std::{io, path::PathBuf};

use multifora_platform::{
    craft::{EngineInstaller, EngineLocator},
    filesystem::paths::absolute_path,
    profile::Profile,
};

use super::invalid;

#[derive(Debug, Clone)]
pub struct Resources {
    pub root: PathBuf,
    pub engine_cache: PathBuf,
}

impl Resources {
    pub fn discover(profile: &Profile) -> io::Result<Self> {
        let executable = std::env::current_exe()?;
        let installed = executable
            .parent()
            .ok_or_else(|| invalid("Нет каталога приложения"))?;
        let development = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = [installed.to_owned(), development]
            .into_iter()
            .find(|path| path.join("engines/releases.json").is_file())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "Не найдены ресурсы Multifora (engines/releases.json)",
                )
            })?;
        let local = std::env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| profile.home().join("AppData/Local"));
        Ok(Self {
            root: absolute_path(&root)?,
            engine_cache: local.join("Multifora/engines"),
        })
    }

    pub fn installer(&self) -> io::Result<EngineInstaller> {
        EngineInstaller::new(
            EngineLocator::new(self.root.join("engines"), self.engine_cache.clone())?,
            self.root.join("licenses/craft"),
        )
    }
}
