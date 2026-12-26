use crate::windows;
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};
use tauri::State;
#[derive(Clone, Default)]
struct Job {
    running: bool,
    id: String,
    command: String,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    exit: Option<i32>,
    error: Option<String>,
    revision: u64,
    started: Option<Instant>,
}
#[derive(Default)]
pub struct RepairState {
    job: Mutex<Job>,
}
impl RepairState {
    pub fn running(&self) -> bool {
        self.job.lock().map(|j| j.running).unwrap_or(false)
    }
}
#[derive(Serialize)]
pub struct RepairReport {
    running: bool,
    id: String,
    command: String,
    stdout: Option<String>,
    stderr: Option<String>,
    exit: Option<i32>,
    error: Option<String>,
    revision: u64,
    elapsed: u64,
}
#[link(name = "kernel32")]
extern "system" {
    fn GetOEMCP() -> u32;
    fn MultiByteToWideChar(
        cp: u32,
        flags: u32,
        input: *const u8,
        count: i32,
        output: *mut u16,
        size: i32,
    ) -> i32;
}
fn decode(data: &[u8]) -> String {
    if data.is_empty() {
        return String::new();
    }
    let sample = &data[..data.len().min(512)];
    let utf16 = data.starts_with(&[0xff, 0xfe])
        || sample
            .iter()
            .skip(1)
            .step_by(2)
            .filter(|&&b| b == 0)
            .count()
            > sample.len() / 6;
    if utf16 {
        let offset = if data.starts_with(&[0xff, 0xfe]) {
            2
        } else {
            0
        };
        let units: Vec<_> = data[offset..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(s) = std::str::from_utf8(data) {
        return s.into();
    }
    let Ok(n) = i32::try_from(data.len()) else {
        return String::from_utf8_lossy(data).into_owned();
    };
    let cp = unsafe { GetOEMCP() };
    let need = unsafe { MultiByteToWideChar(cp, 0, data.as_ptr(), n, std::ptr::null_mut(), 0) };
    if need <= 0 {
        return String::from_utf8_lossy(data).into_owned();
    }
    let mut units = vec![0u16; need as usize];
    let got = unsafe { MultiByteToWideChar(cp, 0, data.as_ptr(), n, units.as_mut_ptr(), need) };
    if got <= 0 {
        return String::from_utf8_lossy(data).into_owned();
    }
    String::from_utf16_lossy(&units[..got as usize])
}
fn normal_path(p: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(p.trim());
    if !p.is_absolute()
        || p.to_string_lossy().starts_with(r"\\")
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Enter an absolute local drive path".into());
    }
    if !p.ancestors().filter(|a| a.parent().is_some()).all(|a| {
        fs::symlink_metadata(a)
            .map(|m| m.file_attributes() & 0x400 == 0)
            .unwrap_or(false)
    }) {
        return Err("Path unavailable or contains a reparse point".into());
    }
    Ok(p)
}
fn sfc_file(p: &str) -> Result<String, String> {
    let p = normal_path(p)?;
    let win = windows::system_dir()?
        .parent()
        .ok_or("Windows directory unavailable")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !p.is_file()
        || !p
            .canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(win)
    {
        return Err("Choose an existing file within the Windows directory; personal files are not supported".into());
    }
    Ok(p.to_string_lossy().into_owned())
}
fn dism_source(p: &str) -> Result<String, String> {
    let p = normal_path(p)?;
    if !p.is_dir() {
        return Err(
            "Select an existing mounted Windows directory or local sources\\sxs folder".into(),
        );
    }
    if !(p.join("System32").is_dir() && p.join("WinSxS").is_dir())
        && !p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("sxs"))
    {
        return Err("Expected a mounted Windows directory or sources\\sxs folder".into());
    }
    Ok(p.to_string_lossy().into_owned())
}
fn drive(p: &str) -> Result<String, String> {
    let p = p.trim().to_ascii_uppercase();
    let b = p.as_bytes();
    if b.len() != 2
        || !b[0].is_ascii_uppercase()
        || b[1] != b':'
        || !PathBuf::from(format!("{p}\\")).is_dir()
    {
        return Err("Enter an existing drive letter, e.g. C:".into());
    }
    Ok(p)
}
fn spec(id: &str, input: &str) -> Result<(&'static str, Vec<String>, bool), String> {
    let fixed = |exe: &'static str, args: &[&str], change: bool| {
        Ok((exe, args.iter().map(|s| s.to_string()).collect(), change))
    };
    match id {
        "sfc_scan" => fixed("sfc.exe", &["/scannow"], true),
        "sfc_verify" => fixed("sfc.exe", &["/verifyonly"], false),
        "sfc_file_scan" => Ok((
            "sfc.exe",
            vec![format!("/scanfile={}", sfc_file(input)?)],
            true,
        )),
        "sfc_file_verify" => Ok((
            "sfc.exe",
            vec![format!("/verifyfile={}", sfc_file(input)?)],
            false,
        )),
        "sfc_results" => {
            let path = windows::system_dir()?
                .parent()
                .ok_or("Windows directory unavailable")?
                .join("Logs")
                .join("CBS")
                .join("CBS.log");
            Ok((
                "findstr.exe",
                vec!["/c:[SR]".into(), path.to_string_lossy().into_owned()],
                false,
            ))
        }
        "dism_check" => fixed(
            "dism.exe",
            &["/Online", "/Cleanup-Image", "/CheckHealth"],
            false,
        ),
        "dism_scan" => fixed(
            "dism.exe",
            &["/Online", "/Cleanup-Image", "/ScanHealth"],
            false,
        ),
        "dism_restore" => fixed(
            "dism.exe",
            &["/Online", "/Cleanup-Image", "/RestoreHealth"],
            true,
        ),
        "dism_source" => Ok((
            "dism.exe",
            vec![
                "/Online".into(),
                "/Cleanup-Image".into(),
                "/RestoreHealth".into(),
                format!("/Source:{}", dism_source(input)?),
                "/LimitAccess".into(),
            ],
            true,
        )),
        "dism_analyze" => fixed(
            "dism.exe",
            &["/Online", "/Cleanup-Image", "/AnalyzeComponentStore"],
            false,
        ),
        "dism_drivers" => fixed(
            "dism.exe",
            &["/Online", "/Get-Drivers", "/Format:Table"],
            false,
        ),
        "disk_scan" => Ok(("chkdsk.exe", vec![drive(input)?, "/scan".into()], false)),
        "disk_check" => Ok(("chkdsk.exe", vec![drive(input)?], false)),
        "disk_repair" => Ok((
            "chkdsk.exe",
            vec![drive(input)?, "/f".into(), "/r".into()],
            true,
        )),
        "recovery_info" => fixed("reagentc.exe", &["/info"], false),
        "recovery_enable" => fixed("reagentc.exe", &["/enable"], true),
        "dns_flush" => fixed("ipconfig.exe", &["/flushdns"], true),
        "network_info" => fixed("ipconfig.exe", &["/all"], false),
        "network_routes" => fixed("route.exe", &["print"], false),
        "power_sleep" => fixed("powercfg.exe", &["/a"], false),
        "power_requests" => fixed("powercfg.exe", &["/requests"], false),
        "driver_query" => fixed("driverquery.exe", &["/fo", "table"], false),
        _ => Err("This command is not on Fixable's allowlist".into()),
    }
}
fn read_stream<R: Read>(mut pipe: R, state: Arc<RepairState>, stderr: bool) {
    let mut buffer = [0u8; 8192];
    loop {
        match pipe.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                let mut j = state.job.lock().unwrap();
                if stderr {
                    j.stderr.extend_from_slice(&buffer[..n])
                } else {
                    j.stdout.extend_from_slice(&buffer[..n])
                }
                j.revision += 1
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                let mut j = state.job.lock().unwrap();
                j.error = Some(format!("Output capture error: {e}"));
                j.revision += 1;
                break;
            }
        }
    }
}
#[tauri::command]
pub fn repair_start(
    gate: State<'_, Arc<crate::operation_gate::OperationGate>>,
    state: State<'_, Arc<RepairState>>,
    id: String,
    input: String,
    confirmed: bool,
) -> Result<(), String> {
    let (exe, args, change) = spec(&id, &input)?;
    if change && !confirmed {
        return Err("This operation requires confirmation".into());
    }
    let permit = gate.inner().work()?;
    let s = state.inner().clone();
    let command = format!(
        "{} {}",
        exe,
        args.iter()
            .map(|a| if a.contains(' ') || a.contains('[') {
                format!("\"{a}\"")
            } else {
                a.clone()
            })
            .collect::<Vec<_>>()
            .join(" ")
    );
    {
        let mut j = s.job.lock().unwrap();
        if j.running {
            return Err("Another repair command is running".into());
        }
        let revision = j.revision + 1;
        *j = Job {
            running: true,
            id: id.clone(),
            command,
            started: Some(Instant::now()),
            revision,
            ..Default::default()
        }
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let result = (|| -> Result<Option<i32>, String> {
            let mut c = windows::command(exe)?;
            // Do not allow the utility to force dismount or silently schedule a reboot.
            c.current_dir(windows::system_dir()?)
                .args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .stdin(if id == "disk_repair" {
                    Stdio::piped()
                } else {
                    Stdio::null()
                });
            let mut child = c.spawn().map_err(|e| e.to_string())?;
            if id == "disk_repair" {
                if let Some(mut input) = child.stdin.take() {
                    let _ = input.write_all(b"N\r\nN\r\n");
                }
            }
            let stdout = child.stdout.take().ok_or("stdout capture unavailable")?;
            let stderr = child.stderr.take().ok_or("stderr capture unavailable")?;
            let out = s.clone();
            let err = s.clone();
            let a = thread::spawn(move || read_stream(stdout, out, false));
            let b = thread::spawn(move || read_stream(stderr, err, true));
            let status = child.wait().map_err(|e| e.to_string())?;
            let _ = a.join();
            let _ = b.join();
            Ok(status.code())
        })();
        let mut j = s.job.lock().unwrap();
        j.running = false;
        j.revision += 1;
        match result {
            Ok(code) => j.exit = code,
            Err(e) => j.error = Some(e),
        }
    });
    Ok(())
}
#[tauri::command]
pub async fn repair_status(
    state: State<'_, Arc<RepairState>>,
    revision: Option<u64>,
) -> Result<RepairReport, String> {
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let j = s.job.lock().unwrap();
        let changed = revision != Some(j.revision);
        Ok(RepairReport {
            running: j.running,
            id: j.id.clone(),
            command: j.command.clone(),
            stdout: changed.then(|| decode(&j.stdout)),
            stderr: changed.then(|| decode(&j.stderr)),
            exit: j.exit,
            error: j.error.clone(),
            revision: j.revision,
            elapsed: j.started.map(|t| t.elapsed().as_secs()).unwrap_or(0),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn export_sfc_results(
    gate: State<'_, Arc<crate::operation_gate::OperationGate>>,
    state: State<'_, Arc<RepairState>>,
    confirmed: bool,
) -> Result<String, String> {
    if !confirmed {
        return Err("Export confirmation required".into());
    }
    let s = state.inner().clone();
    let permit = gate.inner().work()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let text = {
            let j = s.job.lock().unwrap();
            if j.running
                || j.id != "sfc_results"
                || j.error.is_some()
                || !matches!(j.exit, Some(0) | Some(1))
            {
                return Err("Run Extract SFC report successfully first".into());
            }
            decode(&j.stdout)
        };
        let folder = windows::profile()?.join("Desktop");
        let folder = normal_path(&folder.to_string_lossy())?;
        if !folder.is_dir() {
            return Err("Default Desktop folder unavailable".into());
        }
        let path = folder.join("sfc_results.txt");
        let mut guards = vec![];
        let mut ancestors: Vec<_> = folder.ancestors().collect();
        ancestors.reverse();
        for p in ancestors {
            let h = OpenOptions::new()
                .access_mode(0x80)
                .share_mode(3)
                .custom_flags(0x02000000 | 0x00200000)
                .open(p)
                .map_err(|e| e.to_string())?;
            let m = h.metadata().map_err(|e| e.to_string())?;
            if !m.is_dir() || m.file_attributes() & 0x400 != 0 {
                return Err("Linked Desktop folder rejected".into());
            }
            guards.push(h)
        }
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| {
                format!("Cannot create sfc_results.txt (existing file is never overwritten): {e}")
            })?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn open_tool(id: String) -> Result<(), String> {
    let target = match id.as_str() {
        "update" => "ms-settings:windowsupdate",
        "security" => "windowsdefender:",
        "network" => "ms-settings:network-status",
        "troubleshoot" => "ms-settings:troubleshoot",
        "recovery" => "ms-settings:recovery",
        "storage" => "ms-settings:storagesense",
        "device" => "ms-settings:about",
        _ => return Err("Unknown Windows shortcut".into()),
    };
    windows::shell_open(target)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_shell() {
        assert!(spec("cmd", "/c whoami").is_err());
        assert!(spec("bootrec", "/fixmbr").is_err());
        assert!(spec("disk_repair", "C: & echo bad").is_err())
    }
    #[test]
    fn fixed_command() {
        let (exe, args, change) = spec("sfc_verify", "ignored").unwrap();
        assert_eq!(exe, "sfc.exe");
        assert_eq!(args, vec!["/verifyonly"]);
        assert!(!change)
    }
    #[test]
    fn utf16_decode() {
        assert_eq!(decode(&[0xff, 0xfe, 65, 0, 66, 0]), "AB")
    }
}
