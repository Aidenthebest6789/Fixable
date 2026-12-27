use serde::Serialize;
use std::{
    collections::HashMap,
    ffi::c_void,
    io::Read,
    process::Stdio,
    ptr,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::State;

#[derive(Default)]
pub struct HardwareCache {
    inner: Mutex<(Option<Instant>, Option<serde_json::Value>)>,
}
#[tauri::command]
pub async fn hardware_overview(
    state: State<'_, Arc<HardwareCache>>,
) -> Result<serde_json::Value, String> {
    let cache = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = cache
            .inner
            .lock()
            .map_err(|_| "Hardware cache unavailable")?;
        if c.0.is_some_and(|t| t.elapsed() < Duration::from_secs(45)) {
            return c.1.clone().ok_or("Hardware inventory unavailable".into());
        }
        c.0 = Some(Instant::now());
        let mut command = crate::windows::command(r"WindowsPowerShell\v1.0\powershell.exe")?;
        let mut child = command
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("hardware.ps1"),
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut pipe = child.stdout.take().ok_or("Hardware output unavailable")?;
        let reader = thread::spawn(move || {
            let mut data = Vec::new();
            let mut buffer = [0u8; 8192];
            let mut over = false;
            loop {
                let n = pipe.read(&mut buffer).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                if data.len() + n <= 512 * 1024 {
                    data.extend_from_slice(&buffer[..n]);
                } else {
                    over = true;
                }
            }
            if over {
                Err("Hardware output exceeded limit".to_string())
            } else {
                Ok(data)
            }
        });
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if start.elapsed() > Duration::from_secs(25) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(
                    "Hardware sensor query timed out. Unsupported readings remain unavailable."
                        .into(),
                );
            }
            thread::sleep(Duration::from_millis(100));
        };
        let bytes = reader.join().map_err(|_| "Hardware output failed")??;
        if !status.success() {
            return Err("Hardware provider unavailable".into());
        }
        let mut value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| "Hardware provider returned invalid data")?;
        if !value.is_object() {
            return Err("Invalid hardware inventory".into());
        }
        let mut firmware = 0u32;
        let ok = unsafe { GetFirmwareType(&mut firmware) };
        value["firmware"] = serde_json::json!(if ok == 0 {
            "Unknown"
        } else {
            match firmware {
                1 => "Legacy BIOS",
                2 => "UEFI",
                _ => "Unknown",
            }
        });
        c.1 = Some(value.clone());
        Ok(value)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[link(name = "kernel32")]
extern "system" {
    fn GetFirmwareType(kind: *mut u32) -> i32;
    fn GetTickCount64() -> u64;
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}
#[repr(C)]
#[derive(Default)]
struct ConnectivityHint {
    level: u32,
    cost: u32,
    approaching: u8,
    over: u8,
    roaming: u8,
}
fn internet_hint() -> &'static str {
    // Late binding maintains compatibility with pre-2004 Windows 10.
    let dll: Vec<_> = "iphlpapi.dll".encode_utf16().chain(Some(0)).collect();
    unsafe {
        let module = LoadLibraryExW(dll.as_ptr(), ptr::null_mut(), 0x800); // SYSTEM32 only
        if module.is_null() {
            return "unknown";
        }
        let addr = GetProcAddress(module, b"GetNetworkConnectivityHint\0".as_ptr());
        if addr.is_null() {
            FreeLibrary(module);
            return "unknown";
        }
        let f: unsafe extern "system" fn(*mut ConnectivityHint) -> u32 = std::mem::transmute(addr);
        let mut state = ConnectivityHint::default();
        let rc = f(&mut state);
        FreeLibrary(module);
        if rc != 0 {
            return "unknown";
        }
        match state.level {
            1 => "offline",
            2 => "local",
            3 => "online",
            4 => "limited",
            _ => "unknown",
        }
    }
}
#[derive(Serialize)]
pub struct NetworkState {
    connectivity: &'static str,
    uptime: u64,
}
#[tauri::command]
pub fn network_state() -> NetworkState {
    NetworkState {
        connectivity: internet_hint(),
        uptime: unsafe { GetTickCount64() } / 1000,
    }
}
#[repr(C)]
struct PdhValue {
    status: u32,
    value: f64,
}
#[repr(C)]
struct CounterItem {
    name: *const u16,
    value: PdhValue,
}
#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut usize) -> i32;
    fn PdhAddEnglishCounterW(
        query: usize,
        path: *const u16,
        user: usize,
        counter: *mut usize,
    ) -> i32;
    fn PdhCollectQueryData(query: usize) -> i32;
    fn PdhGetFormattedCounterValue(
        counter: usize,
        format: u32,
        kind: *mut u32,
        value: *mut PdhValue,
    ) -> i32;
    fn PdhGetFormattedCounterArrayW(
        counter: usize,
        format: u32,
        bytes: *mut u32,
        count: *mut u32,
        items: *mut CounterItem,
    ) -> i32;
    fn PdhCloseQuery(query: usize) -> i32;
}
struct Counters {
    query: usize,
    gpu: usize,
    vram: usize,
    disk: usize,
    previous: Option<Instant>,
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
impl Counters {
    fn new() -> Option<Self> {
        let mut query = 0;
        if unsafe { PdhOpenQueryW(ptr::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: &str| {
            let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
            let mut c = 0;
            if unsafe { PdhAddEnglishCounterW(query, wide.as_ptr(), 0, &mut c) } == 0 {
                c
            } else {
                0
            }
        };
        Some(Self {
            query,
            gpu: add(r"\GPU Engine(*)\Utilization Percentage"),
            vram: add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            disk: add(r"\PhysicalDisk(_Total)\% Idle Time"),
            previous: None,
        })
    }
    fn array(counter: usize) -> Option<Vec<(String, f64)>> {
        if counter == 0 {
            return None;
        }
        let mut bytes = 0u32;
        let mut count = 0u32;
        unsafe {
            PdhGetFormattedCounterArrayW(counter, 0x200, &mut bytes, &mut count, ptr::null_mut());
        }
        if bytes == 0 || bytes > 4 * 1024 * 1024 {
            return None;
        }
        // Allocate 8-byte aligned storage for the C counter item array.
        let mut storage = vec![0u64; (bytes as usize + 7) / 8];
        let capacity = storage.len() * 8;
        let item = storage.as_mut_ptr().cast::<CounterItem>();
        if unsafe { PdhGetFormattedCounterArrayW(counter, 0x200, &mut bytes, &mut count, item) }
            != 0
            || count as usize > capacity / std::mem::size_of::<CounterItem>()
        {
            return None;
        }
        let start = storage.as_ptr() as usize;
        let end = start + capacity;
        let mut values = Vec::new();
        for i in 0..count as usize {
            let row = unsafe { &*item.add(i) };
            let address = row.name as usize;
            if !matches!(row.value.status, 0 | 1)
                || !row.value.value.is_finite()
                || row.value.value < 0.0
                || address < start
                || address >= end
                || address % 2 != 0
            {
                continue;
            }
            let max = ((end - address) / 2).min(1024);
            let units = unsafe { std::slice::from_raw_parts(row.name, max) };
            if let Some(n) = units.iter().position(|&x| x == 0) {
                values.push((String::from_utf16_lossy(&units[..n]), row.value.value));
            }
        }
        if values.is_empty() {
            None
        } else {
            Some(values)
        }
    }
    fn sample(&mut self) -> ExtraUsage {
        let now = Instant::now();
        let previous = self.previous.replace(now);
        if unsafe { PdhCollectQueryData(self.query) } != 0
            || !previous.is_some_and(|t| now.duration_since(t) < Duration::from_secs(15))
        {
            return ExtraUsage::default();
        }
        let gpu = Self::array(self.gpu).and_then(|a| {
            let mut engines = HashMap::<String, f64>::new();
            for (name, v) in a {
                // Per-process samples belonging to the same physical GPU engine
                // are summed; report the busiest engine, not a sum of percentages.
                let engine = name
                    .find("luid_")
                    .map(|i| name[i..].to_string())
                    .unwrap_or(name);
                *engines.entry(engine).or_default() += v;
            }
            engines
                .values()
                .copied()
                .reduce(f64::max)
                .map(|v| v.clamp(0.0, 100.0))
        });
        let vram = Self::array(self.vram).map(|a| a.iter().map(|(_, v)| v).sum::<f64>());
        let mut value = PdhValue {
            status: 0,
            value: 0.0,
        };
        let disk = if self.disk != 0
            && unsafe { PdhGetFormattedCounterValue(self.disk, 0x200, ptr::null_mut(), &mut value) }
                == 0
            && matches!(value.status, 0 | 1)
            && value.value.is_finite()
        {
            Some((100.0 - value.value).clamp(0.0, 100.0))
        } else {
            None
        };
        ExtraUsage { gpu, vram, disk }
    }
}
#[derive(Default, Clone, Serialize)]
pub struct ExtraUsage {
    gpu: Option<f64>,
    vram: Option<f64>,
    disk: Option<f64>,
}
#[derive(Default)]
pub struct ExtraMonitor {
    inner: Mutex<(Option<Counters>, Option<Instant>, ExtraUsage)>,
}
#[tauri::command]
pub async fn performance_extra(state: State<'_, Arc<ExtraMonitor>>) -> Result<ExtraUsage, String> {
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut i = s.inner.lock().map_err(|_| "GPU monitor unavailable")?;
        if i.1
            .is_some_and(|t| t.elapsed() < Duration::from_millis(1500))
        {
            return Ok(i.2.clone());
        }
        if i.0.is_none() {
            i.0 = Counters::new();
        }
        let next = i.0.as_mut().map(Counters::sample).unwrap_or_default();
        i.2 = next;
        i.1 = Some(Instant::now());
        Ok(i.2.clone())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn open_website() -> Result<(), String> {
    crate::windows::shell_open("https://fixable-web-browser.web.app")
}
#[tauri::command]
pub async fn set_overlay(app: tauri::AppHandle, enabled: bool) -> Result<bool, String> {
    use tauri::{Emitter, Manager};
    if let Some(w) = app.get_webview_window("performance-overlay") {
        if enabled {
            w.show().map_err(|e| e.to_string())?;
        } else {
            w.close().map_err(|e| e.to_string())?;
            let _ = app.emit("performance-overlay-closed", ());
        }
        return Ok(enabled);
    }
    if !enabled {
        return Ok(false);
    }
    tauri::WebviewWindowBuilder::new(
        &app,
        "performance-overlay",
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("Fixable Performance")
    .inner_size(320.0, 164.0)
    .resizable(false)
    .always_on_top(true)
    .decorations(false)
    .skip_taskbar(true)
    .initialization_script("window.__FIXABLE_OVERLAY__ = true;")
    .on_navigation(crate::local_navigation)
    .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
    .build()
    .map_err(|e| e.to_string())?;
    Ok(true)
}
