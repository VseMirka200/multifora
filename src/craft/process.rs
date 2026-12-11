use crate::storage::checkpoint;
use serde_json::Value;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) struct Report {
    pub stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Report {
    pub(super) fn warnings(&self) -> Vec<String> {
        let stderr = String::from_utf8_lossy(&self.stderr);
        let mut warnings = Vec::new();
        if stderr.to_lowercase().contains("warning") {
            warnings.push(stderr.trim().to_owned());
        }
        if let Ok(value) = serde_json::from_slice::<Value>(&self.stdout) {
            for key in ["warnings", "importWarnings", "diagnostics"] {
                match value.get(key) {
                    Some(Value::Array(entries)) => warnings.extend(entries.iter().map(message)),
                    Some(Value::Null) | None => {}
                    Some(entry) => warnings.push(message(entry)),
                }
            }
        }
        warnings
    }
}

fn message(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

pub(crate) fn run(
    exe: &Path,
    args: &[OsString],
    cancelled: &impl Fn() -> bool,
) -> io::Result<Report> {
    checkpoint(cancelled)?;
    let mut command = Command::new(exe);
    if let Some(parent) = exe.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        command.current_dir(parent);
    }
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .spawn()
        .map_err(|error| io::Error::other(format!("{}: {error}", exe.display())))?;
    let stdout = collect(child.stdout.take().expect("stdout настроен как канал"));
    let stderr = collect(child.stderr.take().expect("stderr настроен как канал"));
    let started = Instant::now();
    let status = loop {
        if let Err(error) = checkpoint(cancelled) {
            break Err(error);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Err(error) => break Err(error),
            _ if started.elapsed() >= Duration::from_secs(900) => {
                break Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("{}: время ожидания истекло", exe.display()),
                ));
            }
            _ => thread::sleep(Duration::from_millis(50)),
        }
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let status = status?;
    let stdout = stdout
        .join()
        .map_err(|_| io::Error::other("Ошибка чтения stdout"))??;
    let stderr = stderr
        .join()
        .map_err(|_| io::Error::other("Ошибка чтения stderr"))??;
    checkpoint(cancelled)?;
    if !status.success() {
        let log = if stderr.is_empty() { &stdout } else { &stderr };
        let tail = String::from_utf8_lossy(&log[log.len().saturating_sub(8000)..]);
        return Err(io::Error::other(format!(
            "{} ({status}): {tail}",
            exe.display()
        )));
    }
    Ok(Report { stdout, stderr })
}

fn collect(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}
