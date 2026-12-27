use crate::windows;
use serde::Serialize;
use std::{ffi::c_void, path::Path, thread, time::Duration};
use sysinfo::{Pid, ProcessesToUpdate, System};
#[derive(Serialize)]
pub struct ProcessRow {
    pid: u32,
    name: String,
    cpu: f32,
    memory: u64,
    path: String,
    start: u64,
    can_end: bool,
    read_rate: f64,
    write_rate: f64,
    runtime: u64,
}
#[link(name = "kernel32")]
extern "system" {
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetProcessTimes(
        handle: *mut c_void,
        creation: *mut u64,
        exit: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
    fn QueryFullProcessImageNameW(
        handle: *mut c_void,
        flags: u32,
        buffer: *mut u16,
        len: *mut u32,
    ) -> i32;
    fn TerminateProcess(handle: *mut c_void, code: u32) -> i32;
    fn IsProcessCritical(handle: *mut c_void, critical:*mut i32)->i32;
}
fn session(pid: u32) -> Option<u32> {
    let mut s = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut s) } != 0 {
        Some(s)
    } else {
        None
    }
}
fn allowed(pid: u32, path: &Path) -> bool {
    if pid <= 4
        || pid == std::process::id()
        || session(pid).is_none()
        || session(pid) != session(std::process::id())
        || session(pid) == Some(0)
    {
        return false;
    }
    let name = path
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if [
        "fixable.exe",
        "msedgewebview2.exe",
        "explorer.exe",
        "taskmgr.exe",
        "securityhealthsystray.exe",
        "msmpeng.exe",
    ]
    .contains(&name.as_str())
    {
        return false;
    }
    let lower = path.to_string_lossy().to_ascii_lowercase();
    let roots = [
        std::env::var_os("ProgramFiles"),
        std::env::var_os("ProgramFiles(x86)"),
        windows::local().ok().map(|p| p.into_os_string()),
    ];
    roots.iter().flatten().any(|r| {
        lower.starts_with(
            &(r.to_string_lossy()
                .trim_end_matches('\\')
                .to_ascii_lowercase()
                + "\\"),
        )
    })
}
#[tauri::command]
pub async fn process_list() -> Result<Vec<ProcessRow>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let sampled_at=std::time::Instant::now();
        thread::sleep(Duration::from_millis(350));
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let seconds=sampled_at.elapsed().as_secs_f64().max(0.1);
        let count = sys.cpus().len().max(1) as f32;
        let mut rows: Vec<_> = sys
            .processes()
            .iter()
            .map(|(pid, p)| ProcessRow {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu: p.cpu_usage() / count,
                memory: p.memory(),
                path: p
                    .exe()
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                start: p.start_time(),
                can_end: p.exe().is_some_and(|x| allowed(pid.as_u32(), x)),
                read_rate:p.disk_usage().read_bytes as f64 / seconds,
                write_rate:p.disk_usage().written_bytes as f64 / seconds,
                runtime:p.run_time(),
            })
            .collect();
        rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        Ok(rows)
    })
    .await
    .map_err(|e| e.to_string())?
}
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
#[tauri::command]
pub async fn end_process(
    gate: tauri::State<'_, std::sync::Arc<crate::operation_gate::OperationGate>>,
    pid: u32,
    start: u64,
    confirmed: bool,
) -> Result<(), String> {
    if !confirmed {
        return Err("Confirmation required".into());
    }
    let permit = gate.inner().work()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let mut sys = System::new();
        let id = Pid::from_u32(pid);
        sys.refresh_processes(ProcessesToUpdate::Some(&[id]), true);
        let p = sys.process(id).ok_or("Process no longer exists")?;
        if p.start_time() != start || !p.exe().is_some_and(|x| allowed(pid, x)) {
            return Err("Process changed or is protected by Fixable".into());
        }
        let raw = unsafe { OpenProcess(0x1000 | 1, 0, pid) };
        if raw.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let h = Handle(raw);
        let (mut c, mut e, mut k, mut u) = (0u64, 0u64, 0u64, 0u64);
        if unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) } == 0
            || c.saturating_sub(116444736000000000) / 10000000 != start
        {
            return Err("Process identity changed".into());
        }
        let mut buf = [0u16; 32768];
        let mut len = buf.len() as u32;
        if unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut len) } == 0 {
            return Err("Process path unavailable".into());
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        if !allowed(pid, Path::new(&path)) {
            return Err("Protected process".into());
        }
        let mut critical=0;
        if unsafe{IsProcessCritical(h.0,&mut critical)}==0||critical!=0{return Err("Windows criticality could not be verified; process protected.".into());}
        if unsafe { TerminateProcess(h.0, 1) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}