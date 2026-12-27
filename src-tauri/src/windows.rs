use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Output},
};
#[link(name = "kernel32")]
extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
}
pub fn system_dir() -> Result<PathBuf, String> {
    let mut buf = [0u16; 32768];
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
    if len == 0 || len as usize >= buf.len() {
        return Err("Cannot locate Windows System32".into());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(
        &buf[..len as usize],
    )))
}
pub fn command(exe: &str) -> Result<Command, String> {
    let dir = system_dir()?;
    let mut c = Command::new(dir.join(exe));
    let root = dir.parent().ok_or("Windows directory not found")?;
    // Do not let a caller's PATH or compatibility settings redirect privileged tools.
    c.current_dir(&dir)
        .env("PATH", std::env::join_paths([dir.as_path(), root]).map_err(|e| e.to_string())?)
        .env("SystemRoot", root)
        .env("WINDIR", root)
        .env("ComSpec", dir.join("cmd.exe"))
        .env_remove("__COMPAT_LAYER");
    c.creation_flags(0x08000000);
    Ok(c)
}
pub fn powershell(script: &str) -> Result<Output, String> {
    command("WindowsPowerShell\\v1.0\\powershell.exe")?
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| e.to_string())
}
pub fn shell_open(target: &str) -> Result<(), String> {
    // Only callers' static or strictly validated targets, never a registry command or user shell string.
    let windows = system_dir()?
        .parent()
        .ok_or("Windows directory not found")?
        .to_path_buf();
    Command::new(windows.join("explorer.exe"))
        .current_dir(&windows)
        .arg(target)
        .creation_flags(0x08000000)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
#[link(name="shell32")]
extern "system" {fn SHGetFolderPathW(hwnd:*mut std::ffi::c_void,csidl:i32,token:*mut std::ffi::c_void,flags:u32,path:*mut u16)->i32;}
fn folder(id:i32)->Result<PathBuf,String>{
    let mut buffer=[0u16;260];
    let result=unsafe{SHGetFolderPathW(std::ptr::null_mut(),id,std::ptr::null_mut(),0,buffer.as_mut_ptr())};
    if result<0{return Err("Windows known folder unavailable".into());}
    let len=buffer.iter().position(|&x|x==0).unwrap_or(buffer.len());
    let p=PathBuf::from(String::from_utf16_lossy(&buffer[..len]));
    if !p.is_absolute()||!p.is_dir(){return Err("Windows known folder unavailable".into());}
    Ok(p)
}
pub fn profile()->Result<PathBuf,String>{folder(0x28)}
pub fn local()->Result<PathBuf,String>{folder(0x1c)}
pub fn output_error(o: &Output) -> Result<(), String> {
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Exit {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr)
        ))
    }
}