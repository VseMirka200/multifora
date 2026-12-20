//! Фоновая проверка и установка шести движков ArtCraft по запросу.
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use multifora_core::formats::Engine;
use multifora_platform::{
    craft::{fetch_latest_release, EngineRelease, ENGINES},
    worker::Cancellation,
};

use crate::controller::Resources;

/// Состояние установленного движка и последней проверки выпусков.
#[derive(Clone, Debug, Default)]
pub struct EngineState {
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub latest: Option<EngineRelease>,
    pub error: Option<String>,
    pub rate_limited: bool,
}

impl EngineState {
    /// Проверяет, можно ли установить найденный официальный выпуск.
    pub fn can_install(&self, engine: Engine) -> bool {
        self.newer_release(engine).is_some()
    }

    fn newer_release(&self, engine: Engine) -> Option<&EngineRelease> {
        self.latest
            .as_ref()
            .filter(|release| release.is_newer_than(engine, self.version.as_deref()))
    }
}

pub enum Action {
    Inspect,
    CheckOnline,
    AutoUpdate,
    Install(Vec<(Engine, EngineRelease)>),
}

enum Event {
    State(Engine, EngineState),
    Status(String),
    Finished,
}

struct Job {
    events: Receiver<Event>,
    cancel: Cancellation,
    checking_online: bool,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Default)]
pub struct EngineSettings {
    pub states: HashMap<Engine, EngineState>,
    pub feedback: String,
    job: Option<Job>,
}

impl EngineSettings {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn checking_online(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.checking_online)
    }

    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel.cancel();
        }
    }

    pub fn updates(&self) -> Vec<(Engine, EngineRelease)> {
        ENGINES
            .into_iter()
            .filter_map(|engine| {
                let state = self.states.get(&engine)?;
                state.path.as_ref()?;
                Some((engine, state.newer_release(engine)?.clone()))
            })
            .collect()
    }

    pub fn start(&mut self, resources: Resources, action: Action) -> io::Result<()> {
        if self.busy() {
            return Err(io::Error::other("Действие с движками уже выполняется"));
        }
        let (sender, events) = mpsc::channel();
        let cancel = Cancellation::default();
        let token = cancel.clone();
        let checking_online = matches!(&action, Action::CheckOnline);
        let initial = match &action {
            Action::Inspect => "Проверка установок",
            Action::CheckOnline => "Проверка выпусков на GitHub",
            Action::AutoUpdate => "Автоматическое обновление движков",
            Action::Install(_) => "Подготовка обновлений",
        };
        thread::Builder::new()
            .name("multifora-engine-settings".into())
            .spawn(move || {
                let installer = match resources.installer() {
                    Ok(installer) => installer,
                    Err(error) => {
                        let _ = sender.send(Event::Status(error.to_string()));
                        let _ = sender.send(Event::Finished);
                        return;
                    }
                };
                let engines = match &action {
                    Action::Install(items) => items.iter().map(|(engine, _)| *engine).collect(),
                    _ => ENGINES.to_vec(),
                };
                for engine in engines {
                    if token.is_cancelled() {
                        break;
                    }
                    let mut state = EngineState::default();
                    let result = (|| -> io::Result<()> {
                        if let Some(installation) = installer.inspect(engine, &token)? {
                            state.path = Some(installation.cli);
                            state.version = installation.version;
                        }
                        match &action {
                            Action::CheckOnline => {
                                state.latest = Some(fetch_latest_release(engine, &token)?)
                            }
                            Action::AutoUpdate
                                if state.path.is_some() && state.version.is_some() =>
                            {
                                state.latest = Some(fetch_latest_release(engine, &token)?);
                            }
                            Action::Install(items) => {
                                state.latest = items
                                    .iter()
                                    .find(|(id, _)| *id == engine)
                                    .map(|(_, release)| release.clone());
                            }
                            _ => {}
                        }
                        if matches!(&action, Action::AutoUpdate | Action::Install(_))
                            && state.can_install(engine)
                        {
                            if let Some(release) = &state.latest {
                                installer.install_release(
                                    engine,
                                    release,
                                    &token,
                                    &mut |status| {
                                        let _ = sender.send(Event::Status(status));
                                    },
                                )?;
                            }
                            if let Some(installation) = installer.inspect(engine, &token)? {
                                state.path = Some(installation.cli);
                                state.version = installation.version;
                            }
                        }
                        Ok(())
                    })();
                    if let Err(error) = result {
                        state.rate_limited = error.kind() == io::ErrorKind::WouldBlock;
                        state.error = Some(error.to_string());
                    }
                    if sender.send(Event::State(engine, state)).is_err() {
                        return;
                    }
                }
                if token.is_cancelled() {
                    let _ = sender.send(Event::Status("Действие отменено.".into()));
                }
                let _ = sender.send(Event::Finished);
            })?;
        self.feedback = initial.into();
        self.job = Some(Job {
            events,
            cancel,
            checking_online,
        });
        Ok(())
    }

    pub fn poll(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        let mut finished = false;
        for _ in 0..64 {
            match job.events.try_recv() {
                Ok(Event::State(engine, mut state)) => {
                    if state.latest.is_none() {
                        state.latest = self.states.get(&engine).and_then(|old| old.latest.clone());
                    }
                    self.states.insert(engine, state);
                }
                Ok(Event::Status(status)) => self.feedback = status,
                Ok(Event::Finished) => {
                    finished = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.feedback = "Поток проверки движков прерван".into();
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.job = None;
            let mut messages = ENGINES
                .into_iter()
                .filter_map(|engine| {
                    self.states.get(&engine).and_then(|state| {
                        state.error.as_ref().map(|error| {
                            if state.rate_limited {
                                error.clone()
                            } else {
                                format!("{}: {error}", engine.id())
                            }
                        })
                    })
                })
                .collect::<Vec<_>>();
            messages.dedup();
            if !messages.is_empty() {
                self.feedback = messages.join("\n");
            } else if self.states.len() == ENGINES.len() && self.feedback != "Действие отменено."
            {
                self.feedback = "Проверка движков завершена".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет, что установить можно только более свежий официальный релиз.
    #[test]
    fn only_newer_official_release_is_installable() {
        let mut state = EngineState {
            version: Some("0.9.9".into()),
            latest: Some(EngineRelease {
                url: "https://github.com/storytold/pdfcraft/releases/download/v0.10.0/pdfcraft-0.10.0-windows-x64-portable.zip".into(),
                size: 1,
                sha256: "a".repeat(64),
            }),
            ..Default::default()
        };
        assert!(state.can_install(Engine::PdfCraft));
        state.version = Some("0.10.0".into());
        assert!(!state.can_install(Engine::PdfCraft));
        assert!(!state.can_install(Engine::WordCraft));
    }
}
