//! Windows named mutex and local pipe, interoperable with QLocalSocket.
//! The listener uses nonblocking Win32 calls on a worker thread.
use super::{decode_payload, encode_payload, invalid, load_token, server_name, token_path, MAX_PAYLOAD};
use crate::{filesystem::ScratchDir, profile::Profile, worker::Cancellation};
use std::{
    ffi::{c_void, OsStr},
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle, OwnedHandle}},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Handle=*mut c_void;
const INVALID_HANDLE:Handle=(-1isize) as Handle;
const ERROR_ALREADY_EXISTS:i32=183;
const ERROR_BROKEN_PIPE:i32=109;
const ERROR_NO_DATA:i32=232;
const ERROR_PIPE_NOT_CONNECTED:i32=233;
const ERROR_PIPE_CONNECTED:i32=535;
const ERROR_PIPE_LISTENING:i32=536;
const PIPE_NOWAIT:u32=1;
const PIPE_REJECT_REMOTE_CLIENTS:u32=8;
const PIPE_ACCESS_DUPLEX:u32=3;
const FILE_FLAG_FIRST_PIPE_INSTANCE:u32=0x00080000;

#[link(name="kernel32")]
extern "system"{
    fn CreateMutexW(attributes:*const c_void,initial_owner:i32,name:*const u16)->Handle;
    fn CreateNamedPipeW(name:*const u16,open_mode:u32,pipe_mode:u32,max_instances:u32,out_size:u32,in_size:u32,timeout:u32,attributes:*const c_void)->Handle;
    fn ConnectNamedPipe(pipe:Handle,overlapped:*mut c_void)->i32;
    fn DisconnectNamedPipe(pipe:Handle)->i32;
    fn ReadFile(file:Handle,buffer:*mut c_void,count:u32,read:*mut u32,overlapped:*mut c_void)->i32;
    fn SetNamedPipeHandleState(pipe:Handle,mode:*const u32,max_collection:*const u32,collection_timeout:*const u32)->i32;
}
#[link(name="bcrypt")]
extern "system"{
    fn BCryptGenRandom(algorithm:Handle,buffer:*mut u8,len:u32,flags:u32)->i32;
}

fn wide(text:&OsStr)->Vec<u16>{
    text.encode_wide().chain(Some(0)).collect()
}

pub struct Instance{
    _mutex:OwnedHandle,
    first:bool,
}
impl Instance{
    pub fn acquire()->io::Result<Self>{Self::named("Local\\Multifora_SingleInstance_Mutex")}
    fn named(name:&str)->io::Result<Self>{
        let name=wide(OsStr::new(name));
        // SAFETY: name is a live NUL-terminated UTF-16 string; attributes are default.
        let handle=unsafe{CreateMutexW(null(),0,name.as_ptr())};
        let error=io::Error::last_os_error();
        if handle.is_null(){return Err(error);}
        // SAFETY: CreateMutexW returned an owned valid handle.
        let mutex=unsafe{OwnedHandle::from_raw_handle(handle)};
        Ok(Self{_mutex:mutex,first:error.raw_os_error()!=Some(ERROR_ALREADY_EXISTS)})
    }
    pub fn is_first(&self)->bool{self.first}
}

pub fn ensure_token(profile:&Profile)->io::Result<String>{
    if let Some(token)=load_token(profile)?{return Ok(token);}
    fs::create_dir_all(profile.directory())?;
    let mut random=[0u8;16];
    // SAFETY: system-preferred RNG accepts a null algorithm and this writable buffer.
    let status=unsafe{BCryptGenRandom(null_mut(),random.as_mut_ptr(),random.len() as u32,2)};
    if status<0{return Err(io::Error::other(format!("BCryptGenRandom: {status}")));}
    let token=random.iter().map(|b|format!("{b:02x}")).collect::<String>();
    let scratch=ScratchDir::new(&profile.directory())?;
    let temp=scratch.path().join("token");
    let mut file=File::create(&temp)?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp,token_path(profile))?;
    Ok(token)
}

fn pipe_path(profile:&Profile,token:&str)->String{
    format!("\\\\.\\pipe\\{}",server_name(profile,Some(token)))
}
fn disconnect(pipe:Handle){
    // SAFETY: the owned pipe remains open on the calling thread.
    unsafe{DisconnectNamedPipe(pipe);}
}

pub struct LocalFileServer{
    pub files:Receiver<Vec<PathBuf>>,
    pub errors:Receiver<String>,
    cancel:Cancellation,
    thread:Option<JoinHandle<()>>,
}
impl LocalFileServer{
    pub fn start(profile:Profile)->io::Result<Self>{
        let token=load_token(&profile)?.ok_or_else(||invalid("IPC-токен недоступен"))?;
        let name=wide(OsStr::new(&pipe_path(&profile,&token)));
        // SAFETY: valid UTF-16 name, synchronous duplex byte pipe, default security.
        let pipe=unsafe{CreateNamedPipeW(name.as_ptr(),PIPE_ACCESS_DUPLEX|FILE_FLAG_FIRST_PIPE_INSTANCE,PIPE_NOWAIT|PIPE_REJECT_REMOTE_CLIENTS,1,4096,65536,0,null())};
        if pipe==INVALID_HANDLE{return Err(io::Error::last_os_error());}
        // SAFETY: handle is owned and valid; it is closed when the worker exits.
        let pipe=unsafe{OwnedHandle::from_raw_handle(pipe)};
        let (send,files)=mpsc::channel();
        let (report,errors)=mpsc::channel();
        let cancel=Cancellation::default();
        let stopped=cancel.clone();
        let thread=thread::Builder::new().name("multifora-ipc".into()).spawn(move||{
            let handle=pipe.as_raw_handle();
            let mut connection=None;
            let mut buffer=Vec::new();
            let mut pending=Vec::new();
            let mut flush_at=None;
            let mut bytes=[0u8;8192];
            while !stopped.is_cancelled(){
                if connection.is_none(){
                    // SAFETY: nonblocking pipe; no OVERLAPPED pointer required.
                    let ok=unsafe{ConnectNamedPipe(handle,null_mut())};
                    let error=io::Error::last_os_error();
                    if ok!=0||error.raw_os_error()==Some(ERROR_PIPE_CONNECTED){connection=Some(Instant::now());}
                    else if matches!(error.raw_os_error(),Some(ERROR_NO_DATA|ERROR_PIPE_NOT_CONNECTED)){disconnect(handle);}
                    else if error.raw_os_error()!=Some(ERROR_PIPE_LISTENING){
                        let _=report.send(format!("IPC: {error}"));
                        break;
                    }
                }
                if let Some(start)=connection{
                    if start.elapsed()>Duration::from_secs(5){
                        let _=report.send("IPC: соединение не завершено за 5 секунд".into());
                        disconnect(handle);connection=None;buffer.clear();
                    }else{
                        let mut read=0u32;
                        // SAFETY: live pipe, writable stack buffer and byte-count pointer.
                        let ok=unsafe{ReadFile(handle,bytes.as_mut_ptr().cast(),bytes.len() as u32,&mut read,null_mut())};
                        if ok!=0{
                            buffer.extend_from_slice(&bytes[..read as usize]);
                            if buffer.len()>MAX_PAYLOAD{
                                let _=report.send("IPC: превышен лимит данных".into());
                                disconnect(handle);connection=None;buffer.clear();
                            }
                        }else{
                            let error=io::Error::last_os_error();
                            if matches!(error.raw_os_error(),Some(ERROR_BROKEN_PIPE|ERROR_PIPE_NOT_CONNECTED)){
                                match load_token(&profile).and_then(|token|token.ok_or_else(||invalid("IPC-токен недоступен"))).and_then(|token|decode_payload(&token,&buffer)){
                                    Ok(paths) if !paths.is_empty()=>{pending.extend(paths);flush_at=Some(Instant::now()+Duration::from_millis(350));}
                                    Ok(_)=>{let _=report.send("IPC: нет допустимых файлов".into());}
                                    Err(error)=>{let _=report.send(error.to_string());}
                                }
                                disconnect(handle);connection=None;buffer.clear();
                            }else if error.raw_os_error()!=Some(ERROR_NO_DATA){
                                let _=report.send(format!("IPC: {error}"));
                                disconnect(handle);connection=None;buffer.clear();
                            }
                        }
                    }
                }
                if flush_at.is_some_and(|at|Instant::now()>=at){
                    if send.send(std::mem::take(&mut pending)).is_err(){break;}
                    flush_at=None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            disconnect(handle);
        })?;
        Ok(Self{files,errors,cancel,thread:Some(thread)})
    }
    pub fn close(&mut self){
        self.cancel.cancel();
        if let Some(thread)=self.thread.take(){let _=thread.join();}
    }
}
impl Drop for LocalFileServer{fn drop(&mut self){self.close();}}

pub fn send_files_to_running_instance(profile:&Profile,paths:&[PathBuf],retries:usize,delay:Duration)->io::Result<bool>{
    if paths.is_empty(){return Ok(false);}
    let Some(token)=load_token(profile)? else{return Ok(false);};
    let payload=encode_payload(&token,paths)?;
    let name=pipe_path(profile,&token);
    for _ in 0..retries{
        if let Ok(mut pipe)=OpenOptions::new().read(true).write(true).open(&name){
            let mode=PIPE_NOWAIT;
            // SAFETY: valid pipe handle and mode pointer, optional arguments null.
            if unsafe{SetNamedPipeHandleState(pipe.as_raw_handle(),&mode,null(),null())}==0{
                return Err(io::Error::last_os_error());
            }
            let start=Instant::now();
            let mut sent=0;
            while sent<payload.len() && start.elapsed()<Duration::from_millis(500){
                match pipe.write(&payload[sent..]){
                    Ok(n)=>sent+=n,
                    Err(error) if error.kind()==io::ErrorKind::WouldBlock||error.raw_os_error()==Some(ERROR_NO_DATA)=>{},
                    Err(error)=>return Err(error),
                }
                if sent<payload.len(){thread::sleep(Duration::from_millis(10));}
            }
            // Drop the client so the server processes the completed frame.
            if sent==payload.len(){return Ok(true);}
            return Err(io::Error::new(io::ErrorKind::TimedOut,"IPC: не удалось отправить полный список"));
        }
        thread::sleep(delay);
    }
    Ok(false)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn windows_mutex_and_real_named_pipe(){
        let unique=ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile=Profile::from_home(unique.path().to_owned());
        let name=format!("Local\\MultiforaTest_{}_{}",std::process::id(),server_name(&profile,None));
        let first=Instance::named(&name).unwrap();
        let second=Instance::named(&name).unwrap();
        assert!(first.is_first());
        assert!(!second.is_first());
        let token=ensure_token(&profile).unwrap();
        assert_eq!(load_token(&profile).unwrap(),Some(token));
        let file=unique.path().join("тест.txt");
        fs::write(&file,b"data").unwrap();
        let mut server=LocalFileServer::start(profile.clone()).unwrap();
        assert!(send_files_to_running_instance(&profile,std::slice::from_ref(&file),50,Duration::from_millis(20)).unwrap());
        assert_eq!(server.files.recv_timeout(Duration::from_secs(7)).unwrap(),vec![file]);
        server.close();
    }
}
