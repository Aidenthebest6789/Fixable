// One-way local pipe for a short-lived UAC repair helper. No commands are read from IPC.
// A fresh unpredictable name and Windows' local-only pipe flag isolate each operation.
use std::{ffi::{c_void,OsString}, fs::{File,OpenOptions}, io::{Read,Write}, os::windows::{io::{FromRawHandle,AsRawHandle},fs::OpenOptionsExt}, ptr, thread, time::{Duration,Instant}};
type Handle=*mut c_void;
#[link(name="kernel32")]
extern "system" {
    fn CreateNamedPipeW(name:*const u16, open:u32, mode:u32, instances:u32, out:u32, input:u32, timeout:u32, security:*const c_void)->Handle;
    fn ConnectNamedPipe(pipe:Handle, overlapped:*mut c_void)->i32;
    fn SetNamedPipeHandleState(pipe:Handle, mode:*const u32, max:*const u32, timeout:*const u32)->i32;
}
#[link(name="bcrypt")]
extern "system" {
    fn BCryptGenRandom(alg:Handle, buffer:*mut u8, size:u32, flags:u32)->i32;
}
fn path(nonce:&str)->Result<String,String>{
    if nonce.len()!=32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {return Err("Invalid repair channel".into());}
    Ok(format!(r"\\.\pipe\Fixable-Repair-{nonce}"))
}
pub fn create()->Result<(String,File),String>{
    let mut bytes=[0u8;16];
    if unsafe{BCryptGenRandom(ptr::null_mut(),bytes.as_mut_ptr(),16,2)}!=0{return Err("Cannot create repair channel".into());}
    let nonce=bytes.iter().map(|v|format!("{v:02x}")).collect::<String>();
    let name:Vec<u16>=path(&nonce)?.encode_utf16().chain(Some(0)).collect();
    // Duplex handle allows switching to blocking reads. Protocol is strictly helper-to-UI.
    let h=unsafe{CreateNamedPipeW(name.as_ptr(),0x00080003,0x00000009,1,0,65536,0,ptr::null())};
    if h as isize == -1 {return Err(std::io::Error::last_os_error().to_string());}
    Ok((nonce,unsafe{File::from_raw_handle(h)}))
}
pub fn connect_server(pipe:&File)->Result<(),String>{
    let h=pipe.as_raw_handle();
    let deadline=Instant::now()+Duration::from_secs(30);
    loop{
        let ok=unsafe{ConnectNamedPipe(h,ptr::null_mut())};
        let code=std::io::Error::last_os_error().raw_os_error();
        if ok!=0 || code==Some(535) {break;}
        if code!=Some(536) || Instant::now()>=deadline{return Err("Elevated repair helper did not connect".into());}
        thread::sleep(Duration::from_millis(50));
    }
    let mode=0u32;
    if unsafe{SetNamedPipeHandleState(h,&mode,ptr::null(),ptr::null())}==0{return Err(std::io::Error::last_os_error().to_string());}
    Ok(())
}
// SECURITY_IDENTIFICATION prevents a lower-privilege pipe server from impersonating the elevated helper.
pub fn client(nonce:&str)->Result<File,String>{OpenOptions::new().write(true).security_qos_flags(0x00010000).open(path(nonce)?).map_err(|e|e.to_string())}
pub fn send(pipe:&mut File, kind:u8, bytes:&[u8])->std::io::Result<()> {
    if bytes.len()>8192{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"oversized repair frame"));}
    let mut header=[0u8;5];header[0]=kind;header[1..].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    pipe.write_all(&header)?;pipe.write_all(bytes)
}
fn read_wait(pipe:&mut File, mut bytes:&mut [u8])->Result<(),String>{
    while !bytes.is_empty(){match pipe.read(bytes){
        Ok(0)=>return Err("Elevated repair helper disconnected".into()),
        Ok(n)=>{let (_,rest)=bytes.split_at_mut(n);bytes=rest;},
        Err(e) if matches!(e.raw_os_error(),Some(232|536))||e.kind()==std::io::ErrorKind::WouldBlock=>thread::sleep(Duration::from_millis(40)),
        Err(e)=>return Err(e.to_string())
    }}
    Ok(())
}
pub fn receive(pipe:&mut File)->Result<(u8,Vec<u8>),String>{
    let mut header=[0u8;5];read_wait(pipe,&mut header)?;
    let len=u32::from_le_bytes(header[1..].try_into().unwrap()) as usize;
    if len>8192 || header[0]>3{return Err("Invalid repair message".into());}
    let mut bytes=vec![0;len];read_wait(pipe,&mut bytes)?;
    Ok((header[0],bytes))
}
pub fn runas(nonce:&str,id:&str,input:&str)->Result<(),String>{
    let args=[OsString::from("--fixable-repair-helper"),OsString::from(nonce),OsString::from(id),OsString::from(input)];
    match crate::elevation::launch_admin(&args).map_err(|e|e.to_string())?{
        crate::elevation::Launch::Relaunched=>Ok(()),
        _=>Err("Administrator approval was cancelled.".into())
    }
}
