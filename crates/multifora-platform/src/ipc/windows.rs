//! Именованный мьютекс и локальный канал Windows, совместимый с QLocalSocket.
//! Поток прослушивания использует неблокирующие вызовы Win32.
use super::{
    decode_paths, encode_payload, invalid, load_token, server_name, token_path, MAX_PAYLOAD,
};
use crate::{filesystem::ScratchDir, profile::Profile, worker::Cancellation};
use std::{
    ffi::{c_void, OsStr},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Handle = *mut c_void;
const INVALID_HANDLE: Handle = (-1isize) as Handle;
const ERROR_ALREADY_EXISTS: i32 = 183;
const ERROR_BROKEN_PIPE: i32 = 109;
const ERROR_NO_DATA: i32 = 232;
const ERROR_PIPE_NOT_CONNECTED: i32 = 233;
const ERROR_PIPE_CONNECTED: i32 = 535;
const ERROR_PIPE_LISTENING: i32 = 536;
const PIPE_NOWAIT: u32 = 1;
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 8;
const PIPE_ACCESS_DUPLEX: u32 = 3;
const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x00080000;
const END_FRAME: &[u8] = b"END:\n";
const ACK: &[u8] = b"OK\n";

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *const c_void, initial_owner: i32, name: *const u16) -> Handle;
    fn CreateNamedPipeW(
        name: *const u16,
        open_mode: u32,
        pipe_mode: u32,
        max_instances: u32,
        out_size: u32,
        in_size: u32,
        timeout: u32,
        attributes: *const c_void,
    ) -> Handle;
    fn ConnectNamedPipe(pipe: Handle, overlapped: *mut c_void) -> i32;
    fn DisconnectNamedPipe(pipe: Handle) -> i32;
    fn ReadFile(
        file: Handle,
        buffer: *mut c_void,
        count: u32,
        read: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn WriteFile(
        file: Handle,
        buffer: *const c_void,
        count: u32,
        written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn SetNamedPipeHandleState(
        pipe: Handle,
        mode: *const u32,
        max_collection: *const u32,
        collection_timeout: *const u32,
    ) -> i32;
}
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(algorithm: Handle, buffer: *mut u8, len: u32, flags: u32) -> i32;
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(Some(0)).collect()
}

pub struct Instance {
    _mutex: OwnedHandle,
    first: bool,
}
impl Instance {
    pub fn acquire() -> io::Result<Self> {
        Self::named("Local\\Multifora_SingleInstance_Mutex")
    }
    fn named(name: &str) -> io::Result<Self> {
        let name = wide(OsStr::new(name));
        // SAFETY: имя в UTF-16 действительное и оканчивается нулём, атрибуты по умолчанию.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        let error = io::Error::last_os_error();
        if handle.is_null() {
            return Err(error);
        }
        // SAFETY: CreateMutexW вернул действительный дескриптор, которым владеет обёртка.
        let mutex = unsafe { OwnedHandle::from_raw_handle(handle) };
        Ok(Self {
            _mutex: mutex,
            first: error.raw_os_error() != Some(ERROR_ALREADY_EXISTS),
        })
    }
    pub fn is_first(&self) -> bool {
        self.first
    }
}

pub fn ensure_token(profile: &Profile) -> io::Result<String> {
    if let Some(token) = load_token(profile)? {
        return Ok(token);
    }
    fs::create_dir_all(profile.directory())?;
    let mut random = [0u8; 16];
    // SAFETY: системный генератор принимает нулевой указатель на алгоритм и доступный для записи буфер.
    let status =
        unsafe { BCryptGenRandom(null_mut(), random.as_mut_ptr(), random.len() as u32, 2) };
    if status < 0 {
        return Err(io::Error::other(format!("BCryptGenRandom: {status}")));
    }
    let token = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let scratch = ScratchDir::new(&profile.directory())?;
    let temp = scratch.path().join("token");
    let mut file = File::create(&temp)?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, token_path(profile))?;
    Ok(token)
}

fn pipe_path(profile: &Profile, token: &str) -> String {
    format!("\\\\.\\pipe\\{}", server_name(profile, Some(token)))
}
fn disconnect(pipe: Handle) {
    // SAFETY: поток вызова владеет открытым дескриптором канала.
    unsafe {
        DisconnectNamedPipe(pipe);
    }
}

pub struct LocalFileServer {
    pub files: Receiver<Vec<PathBuf>>,
    pub errors: Receiver<String>,
    cancel: Cancellation,
    thread: Option<JoinHandle<()>>,
}
impl LocalFileServer {
    pub fn start(profile: Profile) -> io::Result<Self> {
        Self::start_with_delivery(profile, false)
    }

    /// Подтверждает принятие путей только после их публикации в очереди профиля.
    pub fn start_persistent(profile: Profile) -> io::Result<Self> {
        Self::start_with_delivery(profile, true)
    }

    fn start_with_delivery(profile: Profile, persistent: bool) -> io::Result<Self> {
        let token = load_token(&profile)?.ok_or_else(|| invalid("IPC-токен недоступен"))?;
        let name = wide(OsStr::new(&pipe_path(&profile, &token)));
        // SAFETY: имя UTF-16 корректно, канал двусторонний синхронный, защита по умолчанию.
        let pipe = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                65536,
                0,
                null(),
            )
        };
        if pipe == INVALID_HANDLE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: рабочий поток владеет действительным дескриптором и закроет его при выходе.
        let pipe = unsafe { OwnedHandle::from_raw_handle(pipe) };
        let (send, files) = mpsc::channel();
        let (report, errors) = mpsc::sync_channel(32);
        let cancel = Cancellation::default();
        let stopped = cancel.clone();
        let thread = thread::Builder::new()
            .name("multifora-ipc".into())
            .spawn(move || {
                let handle = pipe.as_raw_handle();
                let mut connection = None;
                let mut handled = false;
                let mut buffer = Vec::new();
                let mut bytes = [0u8; 8192];
                let accept = |paths: Vec<PathBuf>| {
                    if persistent {
                        super::enqueue_files(&profile, &paths)
                    } else {
                        send.send(paths)
                            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))
                    }
                };
                while !stopped.is_cancelled() {
                    if connection.is_none() {
                        // SAFETY: канал неблокирующий и допускает вызов без OVERLAPPED.
                        let ok = unsafe { ConnectNamedPipe(handle, null_mut()) };
                        let error = io::Error::last_os_error();
                        if ok != 0
                            || matches!(
                                error.raw_os_error(),
                                Some(ERROR_PIPE_CONNECTED | ERROR_NO_DATA)
                            )
                        {
                            connection = Some(Instant::now());
                            handled = false;
                        } else if error.raw_os_error() == Some(ERROR_PIPE_NOT_CONNECTED) {
                            disconnect(handle);
                        } else if error.raw_os_error() != Some(ERROR_PIPE_LISTENING) {
                            let _ = report.try_send(format!("IPC: {error}"));
                            break;
                        }
                    }
                    if let Some(start) = connection {
                        if start.elapsed() > Duration::from_secs(5) {
                            let _ =
                                report.try_send("IPC: соединение не завершено за 5 секунд".into());
                            disconnect(handle);
                            connection = None;
                            buffer.clear();
                        } else {
                            let mut read = 0u32;
                            // SAFETY: канал открыт, буфер на стеке и счётчик байтов доступны для записи.
                            let ok = unsafe {
                                ReadFile(
                                    handle,
                                    bytes.as_mut_ptr().cast(),
                                    bytes.len() as u32,
                                    &mut read,
                                    null_mut(),
                                )
                            };
                            if ok != 0 {
                                buffer.extend_from_slice(&bytes[..read as usize]);
                                if buffer.len() > MAX_PAYLOAD + END_FRAME.len() {
                                    let _ = report.try_send("IPC: превышен лимит данных".into());
                                    disconnect(handle);
                                    connection = None;
                                    buffer.clear();
                                } else if !handled && buffer.ends_with(END_FRAME) {
                                    let body = &buffer[..buffer.len() - END_FRAME.len()];
                                    match load_token(&profile)
                                        .and_then(|token| {
                                            token.ok_or_else(|| invalid("IPC-токен недоступен"))
                                        })
                                        .and_then(|token| decode_paths(&token, body, !persistent))
                                    {
                                        Ok(paths) if !paths.is_empty() => {
                                            if let Err(error) = accept(paths) {
                                                let _ = report.try_send(error.to_string());
                                                disconnect(handle);
                                                connection = None;
                                                buffer.clear();
                                                continue;
                                            }
                                            let mut written = 0;
                                            // SAFETY: канал открыт, буфер ACK и счётчик записанных байтов действительны.
                                            unsafe {
                                                WriteFile(
                                                    handle,
                                                    ACK.as_ptr().cast(),
                                                    ACK.len() as u32,
                                                    &mut written,
                                                    null_mut(),
                                                );
                                            }
                                        }
                                        Ok(_) => {
                                            let _ = report
                                                .try_send("IPC: нет допустимых файлов".into());
                                        }
                                        Err(error) => {
                                            let _ = report.try_send(error.to_string());
                                        }
                                    }
                                    handled = true;
                                    buffer.clear();
                                }
                            } else {
                                let error = io::Error::last_os_error();
                                if matches!(
                                    error.raw_os_error(),
                                    Some(ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED)
                                ) {
                                    // Прежние клиенты завершают кадр отключением.
                                    if !handled {
                                        match load_token(&profile)
                                            .and_then(|token| {
                                                token.ok_or_else(|| invalid("IPC-токен недоступен"))
                                            })
                                            .and_then(|token| {
                                                decode_paths(&token, &buffer, !persistent)
                                            }) {
                                            Ok(paths) if !paths.is_empty() => {
                                                if let Err(error) = accept(paths) {
                                                    let _ = report.try_send(error.to_string());
                                                }
                                            }
                                            Ok(_) => {
                                                let _ = report
                                                    .try_send("IPC: нет допустимых файлов".into());
                                            }
                                            Err(error) => {
                                                let _ = report.try_send(error.to_string());
                                            }
                                        }
                                    }
                                    disconnect(handle);
                                    connection = None;
                                    buffer.clear();
                                } else if error.raw_os_error() != Some(ERROR_NO_DATA) {
                                    let _ = report.try_send(format!("IPC: {error}"));
                                    disconnect(handle);
                                    connection = None;
                                    buffer.clear();
                                }
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                disconnect(handle);
            })?;
        Ok(Self {
            files,
            errors,
            cancel,
            thread: Some(thread),
        })
    }
    pub fn close(&mut self) {
        self.cancel.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    /// Останавливает сервер с доставкой на диск без ожидания записи профиля.
    pub fn stop_persistent(&mut self) {
        self.cancel.cancel();
        drop(self.thread.take());
    }
}
impl Drop for LocalFileServer {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn send_files_to_running_instance(
    profile: &Profile,
    paths: &[PathBuf],
    retries: usize,
    delay: Duration,
) -> io::Result<bool> {
    if paths.is_empty() {
        return Ok(false);
    }
    let Some(token) = load_token(profile)? else {
        return Ok(false);
    };
    let mut payload = encode_payload(&token, paths)?;
    payload.extend_from_slice(END_FRAME);
    let name = pipe_path(profile, &token);
    for _ in 0..retries {
        if let Ok(mut pipe) = OpenOptions::new().read(true).write(true).open(&name) {
            let mode = PIPE_NOWAIT;
            // SAFETY: дескриптор канала и указатель на режим действительны, необязательные указатели нулевые.
            if unsafe { SetNamedPipeHandleState(pipe.as_raw_handle(), &mode, null(), null()) } == 0
            {
                return Err(io::Error::last_os_error());
            }
            let start = Instant::now();
            let mut sent = 0;
            while sent < payload.len() && start.elapsed() < Duration::from_millis(500) {
                match pipe.write(&payload[sent..]) {
                    Ok(n) => sent += n,
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            || error.raw_os_error() == Some(ERROR_NO_DATA) => {}
                    Err(error) => return Err(error),
                }
                if sent < payload.len() {
                    thread::sleep(Duration::from_millis(10));
                }
            }
            if sent != payload.len() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "IPC: не удалось отправить полный список",
                ));
            }
            // Держим канал открытым до подтверждения приёма кадра.
            // Прежние серверы игнорируют END: и читают кадр при отключении.
            // Без ACK вызывающая сторона сохранит те же пути в очереди на диске.
            // Сравнение ключей путей устраняет повторное добавление.
            let deadline = Instant::now() + Duration::from_millis(500);
            let mut answer = Vec::new();
            let mut bytes = [0; 16];
            while Instant::now() < deadline {
                match pipe.read(&mut bytes) {
                    Ok(n) => {
                        answer.extend_from_slice(&bytes[..n]);
                        if answer.ends_with(ACK) {
                            return Ok(true);
                        }
                        if answer.len() >= 16 {
                            return Ok(false);
                        }
                    }
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            || error.raw_os_error() == Some(ERROR_NO_DATA) => {}
                    Err(error)
                        if matches!(
                            error.raw_os_error(),
                            Some(ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED)
                        ) =>
                    {
                        return Ok(false)
                    }
                    Err(error) => return Err(error),
                }
                thread::sleep(Duration::from_millis(10));
            }
            return Ok(false);
        }
        thread::sleep(delay);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    // Проверяет блокировку экземпляра мьютексом Windows и обмен через реальный именованный канал.
    #[test]
    fn windows_mutex_and_real_named_pipe() {
        let unique = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(unique.path().to_owned());
        let name = format!(
            "Local\\MultiforaTest_{}_{}",
            std::process::id(),
            server_name(&profile, None)
        );
        let first = Instance::named(&name).unwrap();
        let second = Instance::named(&name).unwrap();
        assert!(first.is_first());
        assert!(!second.is_first());
        let token = ensure_token(&profile).unwrap();
        assert_eq!(load_token(&profile).unwrap(), Some(token));
        let file = unique.path().join("тест.txt");
        fs::write(&file, b"data").unwrap();
        let mut server = LocalFileServer::start(profile.clone()).unwrap();
        assert!(send_files_to_running_instance(
            &profile,
            std::slice::from_ref(&file),
            50,
            Duration::from_millis(20)
        )
        .unwrap());
        let delivered = server.files.recv_timeout(Duration::from_secs(7)).unwrap();
        assert_eq!(delivered.as_slice(), std::slice::from_ref(&file));
        server.close();
        let server = LocalFileServer::start_persistent(profile.clone()).unwrap();
        assert!(send_files_to_running_instance(
            &profile,
            std::slice::from_ref(&file),
            50,
            Duration::from_millis(20)
        )
        .unwrap());
        let stored = super::super::read_queued_files(&profile, 1).unwrap();
        assert_eq!(stored.paths, [file]);
        assert!(stored.acknowledge().is_empty());
        assert!(server.files.try_recv().is_err());
    }
}
