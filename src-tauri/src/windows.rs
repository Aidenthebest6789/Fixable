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
    c.current_dir(dir);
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
        .arg(target)
        .creation_flags(0x08000000)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
pub fn profile() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or("User profile unavailable".into())
}
pub fn local() -> Result<PathBuf, String> {
    let p = profile()?.join("AppData").join("Local");
    if p.is_dir() {
        Ok(p)
    } else {
        Err("Local AppData unavailable".into())
    }
}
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
