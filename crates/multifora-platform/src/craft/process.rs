//! Spawn the installed CLI directly, drain both pipes, and kill on cancellation.
use std::{
    ffi::OsString,
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use super::EngineLocator;
use crate::worker::Cancellation;
use multifora_core::formats::Engine;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliOutput {
    pub stdout: String,
    pub stderr: String,
}

fn drain(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

pub fn execute_cli(
    executable: &Path,
    args: &[OsString],
    timeout: Duration,
    cancel: &Cancellation,
) -> io::Result<CliOutput> {
    cancel.checkpoint()?;
    let executable = std::fs::canonicalize(executable)?;
    let mut command = Command::new(&executable);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(parent) = executable.parent() {
        command.current_dir(parent);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn()?;
    let stdout = drain(child.stdout.take().expect("piped stdout"));
    let stderr = drain(child.stderr.take().expect("piped stderr"));
    let start = Instant::now();
    let status = loop {
        if let Err(error) = cancel.checkpoint() {
            break Err(error);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(error) => break Err(error),
        }
        if start.elapsed() >= timeout {
            break Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Истекло время ожидания CLI",
            ));
        }
        thread::sleep(Duration::from_millis(25).min(timeout.saturating_sub(start.elapsed())));
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let read = |handle: thread::JoinHandle<io::Result<Vec<u8>>>| {
        handle
            .join()
            .map_err(|_| io::Error::other("CLI pipe reader panicked"))?
    };
    let stdout = read(stdout)?;
    let stderr = read(stderr)?;
    let status = status?;
    cancel.checkpoint()?;
    let output = CliOutput {
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    };
    if !status.success() {
        let error = if output.stderr.is_empty() {
            &output.stdout
        } else {
            &output.stderr
        };
        let tail = error
            .chars()
            .rev()
            .take(8000)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<String>();
        return Err(io::Error::other(format!("CLI ({status}): {tail}")));
    }
    Ok(output)
}

pub trait CraftRunner {
    fn run(
        &mut self,
        engine: Engine,
        args: &[OsString],
        timeout: Duration,
        cancel: &Cancellation,
    ) -> io::Result<CliOutput>;
}

pub struct InstalledRunner {
    pub locator: EngineLocator,
}

impl CraftRunner for InstalledRunner {
    fn run(
        &mut self,
        engine: Engine,
        args: &[OsString],
        timeout: Duration,
        cancel: &Cancellation,
    ) -> io::Result<CliOutput> {
        let installation = self.locator.require(engine)?;
        execute_cli(&installation.cli, args, timeout, cancel)
    }
}
