//! Запуск CLI напрямую, чтение обоих потоков вывода и остановка при отмене.
use std::{
    ffi::OsString,
    io::{self, Read},
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc::{self, TryRecvError},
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

const STDOUT_LIMIT: usize = 64 * 1024 * 1024;
const STDERR_LIMIT: usize = 256 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Default)]
struct Capture {
    bytes: Vec<u8>,
    truncated: bool,
}

fn drain(
    mut pipe: impl Read + Send + 'static,
    limit: usize,
    stop: Cancellation,
    #[cfg(windows)] raw_pipe: usize,
) -> io::Result<mpsc::Receiver<io::Result<Capture>>> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("artcraft-output".into())
        .spawn(move || {
            let result = (|| {
                let mut capture = Capture::default();
                let mut buffer = [0; 8192];
                loop {
                    stop.checkpoint()?;
                    #[cfg(windows)]
                    let buffer = {
                        use windows_sys::Win32::{
                            Foundation::ERROR_BROKEN_PIPE, System::Pipes::PeekNamedPipe,
                        };
                        let mut available = 0;
                        // SAFETY: поток владеет дескриптором и единственный читает канал.
                        let peeked = unsafe {
                            PeekNamedPipe(
                                raw_pipe as _,
                                std::ptr::null_mut(),
                                0,
                                std::ptr::null_mut(),
                                &mut available,
                                std::ptr::null_mut(),
                            )
                        };
                        if peeked == 0 {
                            let error = io::Error::last_os_error();
                            if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                                break;
                            }
                            return Err(error);
                        }
                        if available == 0 {
                            thread::sleep(POLL_INTERVAL);
                            continue;
                        }
                        let length = buffer.len().min(available as usize);
                        &mut buffer[..length]
                    };
                    #[cfg(not(windows))]
                    let buffer = &mut buffer[..];
                    let count = match pipe.read(buffer) {
                        Ok(0) => break,
                        Ok(count) => count,
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) => return Err(error),
                    };
                    let retained = count.min(limit - capture.bytes.len());
                    capture.bytes.extend_from_slice(&buffer[..retained]);
                    capture.truncated |= count > retained;
                }
                Ok(capture)
            })();
            let _ = sender.send(result);
        })?;
    Ok(receiver)
}

fn capture_ready(
    receiver: &mpsc::Receiver<io::Result<Capture>>,
    capture: &mut Option<Capture>,
) -> io::Result<()> {
    if capture.is_none() {
        match receiver.try_recv() {
            Ok(result) => *capture = Some(result?),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                return Err(io::Error::other(
                    "Поток чтения вывода CLI завершился без результата",
                ))
            }
        }
    }
    Ok(())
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
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }
    #[cfg(windows)]
    let job = windows_job::Job::new()?;
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let start = Instant::now();
    let mut child = command.spawn()?;
    let stop_readers = Cancellation::default();
    let result = (|| {
        #[cfg(windows)]
        job.start(&child)?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("CLI не открыл stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("CLI не открыл stderr"))?;
        #[cfg(windows)]
        let (out_handle, err_handle) = {
            use std::os::windows::io::AsRawHandle;
            (
                stdout.as_raw_handle() as usize,
                stderr.as_raw_handle() as usize,
            )
        };
        let out_reader = drain(
            stdout,
            STDOUT_LIMIT,
            stop_readers.clone(),
            #[cfg(windows)]
            out_handle,
        )?;
        let err_reader = drain(
            stderr,
            STDERR_LIMIT,
            stop_readers.clone(),
            #[cfg(windows)]
            err_handle,
        )?;
        let (mut out, mut err, mut status) = (None, None, None::<ExitStatus>);
        loop {
            cancel.checkpoint()?;
            if status.is_none() {
                status = child.try_wait()?;
            }
            capture_ready(&out_reader, &mut out)?;
            capture_ready(&err_reader, &mut err)?;
            match (status, out, err) {
                (Some(status), Some(out), Some(err)) => return Ok((status, out, err)),
                (pending_status, pending_out, pending_err) => {
                    (status, out, err) = (pending_status, pending_out, pending_err);
                }
            }
            if start.elapsed() >= timeout {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Истекло время ожидания CLI и его вывода",
                ));
            }
            thread::sleep(POLL_INTERVAL.min(timeout.saturating_sub(start.elapsed())));
        }
    })();
    stop_readers.cancel();
    #[cfg(windows)]
    drop(job);
    if result.is_err() {
        #[cfg(unix)]
        kill_group(child.id());
        let _ = child.kill();
        // Ожидание завершения не входит в путь возврата по истечении тайм-аута.
        let _ = thread::Builder::new().spawn(move || child.wait());
    }
    let (status, stdout, stderr) = result?;
    cancel.checkpoint()?;
    let mut output = CliOutput {
        stdout: decode_output(stdout.bytes),
        stderr: decode_output(stderr.bytes),
    };
    if stderr.truncated {
        output.stderr.push_str("\n[Диагностика CLI сокращена]");
    }
    if status.success() && stdout.truncated {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "CLI превысил лимит вывода",
        ));
    }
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

fn decode_output(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

#[cfg(unix)]
fn kill_group(id: u32) {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    if let Ok(id) = i32::try_from(id) {
        // SAFETY: отрицательный идентификатор адресует группу, созданную process_group(0).
        unsafe { kill(-id, 9) };
    }
}

#[cfg(windows)]
mod windows_job;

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
