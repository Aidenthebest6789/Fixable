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
    stdout_truncated: bool,
    stderr_truncated: bool,
    exit: Option<i32>,
    error: Option<String>,
    revision: u64,
    started: Option<Instant>,
    finished: Option<Instant>,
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
const LIVE_OUTPUT_BYTES: usize = 128 * 1024;
const CAPTURE_LIMIT: usize = 4 * 1024 * 1024;
// Trim in large chunks rather than shifting 4 MiB for every pipe read.
fn append_bounded(data: &mut Vec<u8>, truncated: &mut bool, bytes: &[u8]) {
    if bytes.len() >= CAPTURE_LIMIT {
        data.clear(); data.extend_from_slice(&bytes[bytes.len()-CAPTURE_LIMIT..]); *truncated=true; return;
    }
    if data.len() + bytes.len() > CAPTURE_LIMIT {
        let utf16 = looks_utf16(data);
        let mut discard = data.len().saturating_sub(CAPTURE_LIMIT / 2);
        if utf16 { discard += discard % 2; }
        data.drain(..discard);
        *truncated=true;
    }
    data.extend_from_slice(bytes);
}
fn capture(j: &mut Job, stderr: bool, bytes: &[u8]) {
    if stderr {append_bounded(&mut j.stderr,&mut j.stderr_truncated,bytes);}
    else {append_bounded(&mut j.stdout,&mut j.stdout_truncated,bytes);}
    j.revision += 1;
}
fn captured_text(bytes: &[u8], truncated: bool, live: bool) -> String {
    let text=if live {decode_live(bytes)} else {decode(bytes)};
    if truncated {format!("[Fixable] Output limit reached; earlier output was discarded.\n{text}")} else {text}
}

fn looks_utf16(data: &[u8]) -> bool {
    let sample = &data[..data.len().min(512)];
    data.starts_with(&[0xff, 0xfe])
        || sample
            .iter()
            .skip(1)
            .step_by(2)
            .filter(|&&b| b == 0)
            .count()
            > sample.len() / 6
}

fn decode_utf16(data: &[u8]) -> String {
    let offset = if data.starts_with(&[0xff, 0xfe]) {
        2
    } else {
        0
    };
    let units: Vec<_> = data[offset..]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode(data: &[u8]) -> String {
    if data.is_empty() {
        return String::new();
    }
    if looks_utf16(data) {
        return decode_utf16(data);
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
// Keep IPC and the WebView bounded even for unusually large Windows reports.
// The original captured bytes remain available to the existing SFC export.
fn decode_live(data: &[u8]) -> String {
    if data.len() <= LIVE_OUTPUT_BYTES {
        return decode(data);
    }
    let mut start = data.len() - LIVE_OUTPUT_BYTES;
    let text = if looks_utf16(data) {
        // A UTF-16 code unit spans two bytes; preserve alignment when taking a tail.
        start += start % 2;
        // Avoid starting on a low surrogate from a split Unicode character.
        if data.len() - start >= 2 {
            let unit = u16::from_le_bytes([data[start], data[start + 1]]);
            if (0xDC00..=0xDFFF).contains(&unit) {
                start += 2;
            }
        }
        decode_utf16(&data[start..])
    } else {
        // Prefer a complete line where possible, to avoid a partial UTF-8/OEM character.
        let end = (start + 1024).min(data.len());
        if let Some(pos) = data[start..end].iter().position(|&b| b == b'\n') {
            start += pos + 1;
        } else {
            while start < data.len() && data[start] & 0xC0 == 0x80 {
                start += 1;
            }
        }
        decode(&data[start..])
    };
    format!("[Fixable] Earlier output is hidden to keep the live terminal responsive.\n{text}")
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
                capture(&mut j, stderr, &buffer[..n]);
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
    window: tauri::WebviewWindow,
    gate: State<'_, Arc<crate::operation_gate::OperationGate>>,
    state: State<'_, Arc<RepairState>>,
    id: String,
    input: String,
    confirmed: bool,
) -> Result<(), String> {
    if window.label() != "main" {return Err("Repair commands are only available in the main app.".into());}
    if input.len()>32768{return Err("Repair input too long".into());}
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
            if !crate::elevation::is_elevated().map_err(|e|e.to_string())? {
                let (nonce, mut pipe)=crate::repair_helper::create()?;
                crate::repair_helper::runas(&nonce,&id,&input)?;
                crate::repair_helper::connect_server(&pipe)?;
                loop {
                    let (kind,bytes)=crate::repair_helper::receive(&mut pipe)?;
                    match kind {
                        0|1=>{let mut job=s.job.lock().map_err(|_|"Repair unavailable")?;capture(&mut job,kind==1,&bytes);},
                        2=>return if bytes.len()==4 {Ok(Some(i32::from_le_bytes(bytes.try_into().unwrap())))} else {Err("Invalid exit status".into())},
                        3=>return Err(String::from_utf8_lossy(&bytes).into_owned()),
                        _=>return Err("Invalid repair message".into()),
                    }
                }
            }
            // The trusted helper uses CREATE_NO_WINDOW. No cmd.exe or separate console is created.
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
        j.finished = Some(Instant::now());
        j.revision += 1;
        match result {
            Ok(code) => j.exit = code,
            Err(e) => j.error = Some(e),
        }
    });
    Ok(())
}
pub fn run_elevated_repair(args: &[std::ffi::OsString]) -> Result<(), String> {
    if args.len()!=4 {return Err("Invalid repair helper arguments".into());}
    let nonce=args[1].to_str().ok_or("Invalid repair channel")?;
    let id=args[2].to_str().ok_or("Invalid repair ID")?;
    let input=args[3].to_str().ok_or("Invalid repair input")?;
    if input.len()>32768{return Err("Repair input is too long".into());}
    let channel=Arc::new(Mutex::new(crate::repair_helper::client(nonce)?));
    let result=(||->Result<i32,String>{
        let (exe,arguments,_)=spec(id,input)?;
        let mut cmd=windows::command(exe)?;
        cmd.args(arguments).stdout(Stdio::piped()).stderr(Stdio::piped())
            .stdin(if id=="disk_repair"{Stdio::piped()}else{Stdio::null()});
        let mut child=cmd.spawn().map_err(|e|e.to_string())?;
        if let Some(mut stdin)=child.stdin.take(){let _=stdin.write_all(b"N\r\nN\r\n");}
        fn forward<R:Read>(mut source:R, pipe:Arc<Mutex<fs::File>>,kind:u8){
            let mut buf=[0u8;8192];loop{match source.read(&mut buf){
                Ok(0)=>break,Ok(n)=>{if let Ok(mut p)=pipe.lock(){let _=crate::repair_helper::send(&mut p,kind,&buf[..n]);}},
                Err(e) if e.kind()==std::io::ErrorKind::Interrupted=>continue,Err(_)=>break
            }}
        }
        let stdout=child.stdout.take().ok_or("stdout unavailable")?;
        let stderr=child.stderr.take().ok_or("stderr unavailable")?;
        let a=channel.clone();let b=channel.clone();
        let one=thread::spawn(move||forward(stdout,a,0));let two=thread::spawn(move||forward(stderr,b,1));
        let status=child.wait().map_err(|e|e.to_string());
        let _=one.join();let _=two.join();
        Ok(status?.code().unwrap_or(-1))
    })();
    let mut pipe=channel.lock().map_err(|_|"Repair channel unavailable")?;
    match result{Ok(code)=>{let _=crate::repair_helper::send(&mut pipe,2,&code.to_le_bytes());},Err(e)=>{let _=crate::repair_helper::send(&mut pipe,3,&e.as_bytes()[..e.len().min(8192)]);}}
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
            stdout: changed.then(|| captured_text(&j.stdout,j.stdout_truncated,true)),
            stderr: changed.then(|| captured_text(&j.stderr,j.stderr_truncated,true)),
            exit: j.exit,
            error: j.error.clone(),
            revision: j.revision,
            elapsed: j
                .started
                .map(|t| {
                    j.finished
                        .unwrap_or_else(Instant::now)
                        .saturating_duration_since(t)
                        .as_secs()
                })
                .unwrap_or(0),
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
            captured_text(&j.stdout,j.stdout_truncated,false)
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
    fn capture_is_bounded_and_keeps_recent_output() {
        let mut data=vec![b'x';CAPTURE_LIMIT];let mut truncated=false;
        append_bounded(&mut data,&mut truncated,b"new output");
        assert!(truncated && data.len()<=CAPTURE_LIMIT && data.ends_with(b"new output"));
    }
    #[test]
    fn live_utf16_output_remains_readable() {
        let raw: Vec<u8> = std::iter::once(0xfeffu16)
            .chain("Beginning verification\rVerification 27% complete".encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            decode_live(&raw),
            "Beginning verification\rVerification 27% complete"
        );
    }

    #[test]
    fn large_output_keeps_latest_text() {
        let mut raw = vec![b'x'; LIVE_OUTPUT_BYTES + 1024];
        raw.extend_from_slice(b"\nLatest repair output");
        let text = decode_live(&raw);
        assert!(text.starts_with("[Fixable] Earlier output"));
        assert!(text.ends_with("Latest repair output"));
        assert!(text.len() < LIVE_OUTPUT_BYTES + 256);
    }

    #[test]
    fn large_utf16_output_stays_aligned() {
        let mut raw = vec![0xff, 0xfe];
        for unit in "x".repeat(LIVE_OUTPUT_BYTES).encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        for unit in "\rVerification 91% complete".encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        assert!(decode_live(&raw).ends_with("Verification 91% complete"));
    }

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