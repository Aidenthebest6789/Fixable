// Windows-only, read-only health and temperature probes. No driver installation,
// raw disk sectors, vendor commands that modify settings, or persistent process.
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt},
    process::{Command, Stdio},
    ptr,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::State;
#[path = "temperature_native.rs"]
mod temperature_native;

const MAX_OUTPUT: usize = 512 * 1024;
fn capture(mut cmd: Command, seconds: u64) -> Result<Value, String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut pipe = child.stdout.take().ok_or("Sensor output unavailable")?;
    let reader = thread::spawn(move || -> Result<Vec<u8>, String> {
        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        let mut over = false;
        loop {
            let n = pipe.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            if data.len() + n <= MAX_OUTPUT {
                data.extend_from_slice(&buf[..n]);
            } else {
                over = true;
            }
        }
        if over {
            Err("Sensor output exceeded limit".into())
        } else {
            Ok(data)
        }
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if start.elapsed() >= Duration::from_secs(seconds) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Sensor query timed out".into());
        }
        thread::sleep(Duration::from_millis(75));
    };
    // A provider's inherited output handle must not hold this operation indefinitely.
    while !reader.is_finished() {
        if start.elapsed() >= Duration::from_secs(seconds) {
            return Err("Sensor output timed out".into());
        }
        thread::sleep(Duration::from_millis(25));
    }
    if !status.success() {
        return Err("Sensor provider unavailable".into());
    }
    let bytes = reader.join().map_err(|_| "Sensor output failed")??;
    serde_json::from_slice(&bytes).map_err(|_| "Sensor provider returned invalid data".into())
}
fn read_script(script: &str, seconds: u64) -> Result<Value, String> {
    let mut cmd = crate::windows::command(r"WindowsPowerShell\v1.0\powershell.exe")?;
    // Only inbox Windows modules are loaded, including when explicitly elevated.
    cmd.env(
        "PSModulePath",
        crate::windows::system_dir()?.join(r"WindowsPowerShell\v1.0\Modules"),
    )
    .args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script,
    ]);
    capture(cmd, seconds)
}
// Unlike the disk probe, temperatures are streamed as one bounded JSON line
// per provider. An inaccessible/slow WMI namespace must not erase previous rows.
fn temperature_records(probe_nvidia: bool) -> Result<(Vec<Value>, bool), String> {
    let mut cmd = crate::windows::command(r"WindowsPowerShell\v1.0\powershell.exe")?;
    let script = format!(
        "$probeNvidia={};\n{}",
        if probe_nvidia { "$true" } else { "$false" },
        include_str!("temperature.ps1")
    );
    cmd.env(
        "PSModulePath",
        crate::windows::system_dir()?.join(r"WindowsPowerShell\v1.0\Modules"),
    )
    .args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script.as_str(),
    ]);
    let mut child = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|_| "Could not start Windows sensor query")?;
    let mut pipe = child.stdout.take().ok_or("Sensor output unavailable")?;
    let data = Arc::new(Mutex::new(Vec::<u8>::new()));
    let buffer = data.clone();
    let reader = thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = pipe.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Ok(mut bytes) = buffer.lock() {
                let avail = MAX_OUTPUT.saturating_sub(bytes.len());
                let keep = n.min(avail);
                bytes.extend_from_slice(&buf[..keep]);
            } else {
                break;
            }
        }
    });
    let start = Instant::now();
    let mut failed = loop {
        if start.elapsed() >= Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            break true;
        }
        match child.try_wait() {
            Ok(Some(status)) => break !status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break true;
            }
        }
    };
    while !reader.is_finished() && start.elapsed() < Duration::from_secs(8) {
        thread::sleep(Duration::from_millis(20));
    }
    if reader.is_finished() {
        let _ = reader.join();
    } else {
        failed = true;
    }
    let bytes = data.lock().map_err(|_| "Sensor output unavailable")?;
    let records = parse_temperature_records(&bytes);
    Ok((records, failed || bytes.len() >= MAX_OUTPUT))
}
fn parse_temperature_records(bytes: &[u8]) -> Vec<Value> {
    let mut result = Vec::new();
    // Ignore a partially written final record after a timeout.
    for line in bytes.split_inclusive(|&b| b == b'\n').take(12) {
        if !line.ends_with(b"\n") {
            continue;
        }
        if let Ok(v) = serde_json::from_slice::<Value>(line) {
            if matches!(
                v.get("provider").and_then(Value::as_str),
                Some(
                    "LibreHardwareMonitor"
                        | "OpenHardwareMonitor"
                        | "Windows ACPI"
                        | "Windows thermal zone counter"
                        | "LibreHardwareMonitor process"
                        | "NVIDIA driver tool"
                )
            ) && v.get("status").and_then(Value::as_str).is_some()
            {
                result.push(v);
            }
        }
    }
    result
}
fn cpu_temperature_present(rows: &[Value]) -> bool {
    rows.iter().any(|s| {
        s["identifier"]
            .as_str()
            .map(|id| {
                let id = id.to_ascii_lowercase();
                id.contains("/temperature/")
                    && ["/intelcpu/", "/amdcpu/", "/cpu/"]
                        .iter()
                        .any(|prefix| id.starts_with(*prefix))
            })
            .unwrap_or(false)
    })
}
fn gpu_temperature_present(rows: &[Value]) -> bool {
    rows.iter().any(|s| {
        let id = s["identifier"].as_str().unwrap_or("").to_ascii_lowercase();
        let name = s["name"].as_str().unwrap_or("").to_ascii_lowercase();
        [
            "/gpu/",
            "/gpu-",
            "/nvidiagpu/",
            "/atigpu/",
            "/amdgpu/",
            "/intelgpu/",
        ]
        .iter()
        .any(|prefix| id.starts_with(*prefix))
            && ![
                "hot spot",
                "hotspot",
                "junction",
                "memory",
                "vrm",
                "ambient",
                "board",
                "backplate",
                " vr ",
            ]
            .iter()
            .any(|n| name.contains(*n))
    })
}
#[derive(Default)]
pub struct HealthGate {
    native: Mutex<()>,
    temperature: Mutex<()>,
}
#[tauri::command]
pub async fn hardware_temperatures(state: State<'_, Arc<HealthGate>>) -> Result<Value, String> {
    let gate = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=gate.temperature.try_lock().map_err(|_|"Temperature query already running")?;
        let mut sensors=gpu_temperatures();
        let mut providers=vec![json!({"provider":"Windows graphics driver","status":if sensors.is_empty(){"no temperature readings"}else{"reading"}})];
        // Windows and NVML are independent of WMI and of monitoring apps.
        let (nvml,status)=temperature_native::nvidia();
        let probe_nvidia=nvml.is_empty();
        sensors.extend(nvml);
        providers.push(json!({"provider":"NVIDIA NVML","status":status}));
        let mut lhm_running=None;
        match temperature_records(probe_nvidia){
            Ok((records,failed))=>{
                for record in records {
                    let name=record["provider"].as_str().unwrap_or("");
                    if name=="LibreHardwareMonitor process"{
                        lhm_running=Some(record["status"]=="running");
                        continue;
                    }
                    providers.push(json!({"provider":name,"status":record["status"]}));
                    if let Some(rows)=record["sensors"].as_array(){sensors.extend(rows.iter().take(128).cloned());}
                }
                if failed{providers.push(json!({"provider":"Windows WMI","status":"partial query or timeout"}));}
            },
            Err(e)=>providers.push(json!({"provider":"Windows WMI","status":e})),
        }
        // LHM's optional local API also works when classic WMI support is
        // absent (as in some LHM builds). Never turn the server on ourselves.
        if lhm_running==Some(true)&&(!cpu_temperature_present(&sensors)||!gpu_temperature_present(&sensors)){
            let (rows,status)=temperature_native::local_monitor();
            // Do not duplicate WMI sensors already present.
            for row in rows {
                if !sensors.iter().any(|s|s["identifier"]==row["identifier"]){sensors.push(row);}
            }
            providers.push(json!({"provider":"LibreHardwareMonitor local API","status":status}));
        }
        providers.push(json!({"provider":"LibreHardwareMonitor process","status":match lhm_running{Some(true)=>"running",Some(false)=>"not running",None=>"not checked"}}));
        Ok(json!({"sensors":sensors,"providers":providers}))
    }).await.map_err(|e|e.to_string())?
}

#[link(name = "gdi32")]
extern "system" {
    fn D3DKMTEnumAdapters(data: *mut EnumAdapters) -> i32;
    fn D3DKMTQueryAdapterInfo(data: *const QueryAdapter) -> i32;
    fn D3DKMTCloseAdapter(data: *const u32) -> i32;
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterInfo {
    handle: u32,
    luid_low: u32,
    luid_high: i32,
    sources: u32,
    precise: i32,
}
#[repr(C)]
struct EnumAdapters {
    count: u32,
    adapters: [AdapterInfo; 16],
}
#[repr(C)]
struct QueryAdapter {
    handle: u32,
    kind: u32,
    data: *mut c_void,
    size: u32,
}
#[repr(C)]
#[derive(Default)]
struct PerfData {
    index: u32,
    mem_freq: u64,
    max_mem_freq: u64,
    max_mem_oc: u64,
    mem_bandwidth: u64,
    pcie_bandwidth: u64,
    fan: u32,
    power: u32,
    temp: u32,
    powered: u8,
}
fn gpu_temperatures() -> Vec<Value> {
    // WDDM 2.4+ driver performance telemetry, deci-Celsius. Older or
    // non-reporting drivers return an error or zero; omit those readings.
    let mut data = EnumAdapters {
        count: 16,
        adapters: [AdapterInfo::default(); 16],
    };
    let mut result = Vec::new();
    if unsafe { D3DKMTEnumAdapters(&mut data) } != 0 {
        return result;
    }
    for adapter in data.adapters.iter().take((data.count as usize).min(16)) {
        if adapter.handle == 0 {
            continue;
        }
        let mut perf = PerfData::default();
        let query = QueryAdapter {
            handle: adapter.handle,
            kind: 62,
            data: (&mut perf as *mut PerfData).cast(),
            size: std::mem::size_of::<PerfData>() as u32,
        };
        let status = unsafe { D3DKMTQueryAdapterInfo(&query) };
        if status == 0 && (10..1500).contains(&perf.temp) {
            result.push(json!({"name":"GPU main sensor","identifier":format!("/gpu/wddm/{:08x}{:08x}",adapter.luid_high as u32,adapter.luid_low),"value":perf.temp as f64/10.0,"source":"Windows graphics driver"}));
        }
        unsafe {
            D3DKMTCloseAdapter(&adapter.handle);
        }
    }
    result
}
#[link(name = "kernel32")]
extern "system" {
    fn QueryDosDeviceW(name: *const u16, target: *mut u16, max: u32) -> u32;
    fn DeviceIoControl(
        device: *mut c_void,
        code: u32,
        input: *const c_void,
        input_size: u32,
        output: *mut c_void,
        output_size: u32,
        returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}
const QUERY_PROPERTY: u32 = 0x002d1400;
const PREDICT_FAILURE: u32 = 0x002d1100;
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn i16_at(b: &[u8], i: usize) -> Option<i16> {
    Some(i16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn set_u32(b: &mut [u8], i: usize, v: u32) {
    b[i..i + 4].copy_from_slice(&v.to_le_bytes());
}
fn ioctl(file: &File, code: u32, mut b: Vec<u8>, input_len: usize) -> Option<Vec<u8>> {
    let mut n = 0u32;
    let buf = b.as_mut_ptr();
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            code,
            if input_len == 0 {
                ptr::null()
            } else {
                buf.cast()
            },
            input_len as u32,
            buf.cast(),
            b.len() as u32,
            &mut n,
            ptr::null_mut(),
        )
    };
    if ok == 0 || n as usize > b.len() {
        return None;
    }
    b.truncate(n as usize);
    Some(b)
}
fn property(file: &File, prop: u32) -> Option<Vec<u8>> {
    let mut b = vec![0u8; 4096];
    set_u32(&mut b, 0, prop);
    ioctl(file, QUERY_PROPERTY, b, 12)
}
fn descriptor_string(b: &[u8], offset: usize) -> Option<String> {
    let i = u32_at(b, offset)? as usize;
    if i < 36 || i >= b.len() {
        return None;
    }
    let bytes = &b[i..];
    let end = bytes.iter().position(|&v| v == 0)?;
    let s = String::from_utf8_lossy(&bytes[..end.min(256)])
        .trim()
        .to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}
fn disk_indices() -> Vec<u32> {
    let mut names = vec![0u16; 65536];
    let n =
        unsafe { QueryDosDeviceW(ptr::null(), names.as_mut_ptr(), names.len() as u32) } as usize;
    if n == 0 || n > names.len() {
        return Vec::new();
    }
    let mut indexes = names[..n]
        .split(|&u| u == 0)
        .filter_map(|s| {
            let name = String::from_utf16_lossy(s);
            name.strip_prefix("PhysicalDrive")?
                .parse::<u32>()
                .ok()
                .filter(|&i| i < 4096)
        })
        .collect::<Vec<_>>();
    indexes.sort_unstable();
    indexes.dedup();
    indexes.truncate(32);
    indexes
}
fn temperature_descriptor(b: &[u8]) -> Option<i16> {
    // TemperatureInfo starts at 24; each entry is 16 bytes.
    if b.len() < 24 {
        return None;
    }
    let size = u32_at(b, 4)? as usize;
    if size < 24 || size > b.len() {
        return None;
    }
    let count = u16::from_le_bytes(b[12..14].try_into().ok()?) as usize;
    if count > (size - 24) / 16 {
        return None;
    }
    let mut max = None;
    for i in 0..count {
        let temp = i16_at(b, 24 + 16 * i + 2)?;
        if (1..150).contains(&temp) {
            max = Some(max.map_or(temp, |v: i16| v.max(temp)));
        }
    }
    max
}
fn nvme_log(b: &[u8]) -> Option<Value> {
    // Descriptor consists of 8-byte header + 40-byte protocol structure.
    if u32_at(b, 0)? < 48 || u32_at(b, 4)? < 48 || u32_at(b, 8)? != 3 || u32_at(b, 12)? != 2 {
        return None;
    }
    let off = u32_at(b, 24)? as usize;
    let len = u32_at(b, 28)? as usize;
    if off < 40 || len < 512 {
        return None;
    }
    let start = 8usize.checked_add(off)?;
    let p = b.get(start..start.checked_add(512)?)?;
    if p.iter().all(|&v| v == 0) || p.iter().all(|&v| v == 255) {
        return None;
    }
    let kelvin = u16::from_le_bytes([p[1], p[2]]);
    let c = (kelvin as f64) - 273.15;
    let temperature = if (0.0..150.0).contains(&c) && kelvin != 0 {
        Some(c)
    } else {
        None
    };
    let spare = if p[3] <= 100 { Some(p[3]) } else { None };
    let limit = if p[4] <= 100 { Some(p[4]) } else { None };
    let counter = |i: usize| -> Option<String> {
        let value = u128::from_le_bytes(p.get(i..i + 16)?.try_into().ok()?);
        if value == u128::MAX {
            None
        } else {
            Some(value.to_string())
        }
    };
    let media_errors = counter(160);
    let power_on_hours = counter(128);
    Some(
        json!({"critical_warning":p[0],"temperature":temperature,"wear":p[5],"spare":spare,"spare_threshold":limit,"media_errors":media_errors,"power_on_hours":power_on_hours}),
    )
}
fn probe_disk(index: u32) -> Value {
    let path = format!(r"\\.\PhysicalDrive{index}");
    // Explicit admin check may use read access if the driver's metadata
    // query requires it; the normal monitor opens with zero requested access.
    let opened = if crate::elevation::is_elevated().unwrap_or(false) {
        OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(&path)
            .or_else(|_| OpenOptions::new().access_mode(0).share_mode(3).open(&path))
    } else {
        OpenOptions::new().access_mode(0).share_mode(3).open(&path)
    };
    let file = match opened {
        Ok(f) => f,
        Err(e) => {
            return json!({"index":index,"name":format!("Physical drive {index}"),"access_denied":e.raw_os_error()==Some(5),"query_error":true})
        }
    };
    let desc = property(&file, 0);
    let name = desc
        .as_ref()
        .and_then(|b| descriptor_string(b, 16))
        .unwrap_or_else(|| format!("Physical drive {index}"));
    let serial = desc.as_ref().and_then(|b| descriptor_string(b, 24));
    let bus = desc.as_ref().and_then(|b| u32_at(b, 28));
    let bus_name = match bus {
        Some(17) => "NVMe",
        Some(11) => "SATA",
        Some(3) => "ATA",
        Some(7) => "USB",
        Some(8) => "RAID",
        Some(10) => "SAS",
        Some(1) => "SCSI",
        _ => "Unknown",
    };
    let mut row = json!({"index":index,"name":name,"serial":serial,"bus":bus_name});
    if let Some(t) = property(&file, 52).and_then(|b| temperature_descriptor(&b)) {
        row["temperature"] = json!(t);
        row["temperature_source"] = json!("Windows storage temperature");
    }
    if bus == Some(17) {
        let mut b = vec![0u8; 560]; // query header + protocol-specific data + 512-byte health log
        for (i, v) in [(0, 50), (8, 3), (12, 2), (16, 2), (24, 40), (28, 512)] {
            set_u32(&mut b, i, v);
        }
        if let Some(log) = ioctl(&file, QUERY_PROPERTY, b, 560).and_then(|b| nvme_log(&b)) {
            if let Some(obj) = log.as_object() {
                for (k, v) in obj {
                    if !v.is_null() {
                        row[k.as_str()] = v.clone();
                    }
                }
            }
            if !log["temperature"].is_null() {
                row["temperature_source"] = json!("NVMe SMART composite sensor");
            }
            row["smart_source"] = json!("NVMe SMART health log");
        }
    }
    if row.get("critical_warning").is_none() {
        if let Some(data) = ioctl(&file, PREDICT_FAILURE, vec![0; 516], 0) {
            if data.len() >= 516 {
                if let Some(pred) = u32_at(&data, 0) {
                    row["smart"] = json!(pred != 0);
                    row["smart_source"] = json!("Windows SMART failure prediction");
                }
            }
        }
    }
    row
}
/// Dedicated short-lived child. A slow/broken storage driver cannot hold the
/// UI or an elevated helper forever; parent has a hard timeout.
pub fn run_disk_probe() -> Result<(), String> {
    let native = disk_indices()
        .into_iter()
        .map(probe_disk)
        .collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&native).map_err(|e| e.to_string())?;
    std::io::stdout()
        .write_all(&bytes)
        .map_err(|e| e.to_string())
}
fn scan_drives() -> Result<Value, String> {
    let wmi = thread::spawn(|| read_script(include_str!("drive-health.ps1"), 22));
    let mut cmd = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    cmd.current_dir(crate::windows::system_dir()?)
        .arg("--fixable-disk-probe");
    let native = capture(cmd, 18);
    let managed = wmi.join().map_err(|_| "Windows storage query failed")?;
    if native.is_err() && managed.is_err() {
        return Err("Both storage providers failed; check drive connection or permissions".into());
    }
    Ok(
        json!({"native":native.ok().and_then(|v|v.as_array().cloned()).unwrap_or_default(),"managed":managed.ok().and_then(|v|v.get("disks").and_then(Value::as_array).cloned()).unwrap_or_default()}),
    )
}
#[tauri::command]
pub async fn hardware_drives(state: State<'_, Arc<HealthGate>>) -> Result<Value, String> {
    let gate = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = gate
            .native
            .try_lock()
            .map_err(|_| "Drive query already running")?;
        scan_drives()
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn hardware_drives_admin(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<HealthGate>>,
    operation: State<'_, Arc<crate::operation_gate::OperationGate>>,
) -> Result<Value, String> {
    if window.label() != "main" {
        return Err("Start the read-only check from the dashboard".into());
    }
    let gate = state.inner().clone();
    let permit = operation.inner().work()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let _scan = gate
            .native
            .try_lock()
            .map_err(|_| "Another drive health check is running. Try again shortly.")?;
        let (nonce, mut pipe) = crate::repair_helper::create()?;
        let args = [
            std::ffi::OsString::from("--fixable-drive-health-helper"),
            std::ffi::OsString::from(nonce),
        ];
        match crate::elevation::launch_admin(&args).map_err(|e| e.to_string())? {
            crate::elevation::Launch::Relaunched => {}
            _ => return Err("Administrator approval cancelled".into()),
        }
        crate::repair_helper::connect_server(&pipe)?;
        let mut bytes = Vec::new();
        loop {
            let (kind, frame) = crate::repair_helper::receive(&mut pipe)?;
            match kind {
                0 => {
                    if bytes.len() + frame.len() > MAX_OUTPUT {
                        return Err("Drive output too large".into());
                    }
                    bytes.extend(frame);
                }
                2 => {
                    return serde_json::from_slice(&bytes)
                        .map_err(|_| "Invalid drive health response".into())
                }
                3 => return Err(String::from_utf8_lossy(&frame).into_owned()),
                _ => return Err("Unexpected drive health message".into()),
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn run_elevated_drive_check(args: &[std::ffi::OsString]) -> Result<(), String> {
    if args.len() != 2 {
        return Err("Invalid drive health arguments".into());
    }
    let nonce = args[1].to_str().ok_or("Invalid drive health channel")?;
    let mut channel = crate::repair_helper::client(nonce)?;
    match scan_drives().and_then(|v| serde_json::to_vec(&v).map_err(|e| e.to_string())) {
        Ok(bytes) if bytes.len() <= MAX_OUTPUT => {
            for part in bytes.chunks(8192) {
                crate::repair_helper::send(&mut channel, 0, part).map_err(|e| e.to_string())?;
            }
            crate::repair_helper::send(&mut channel, 2, &[]).map_err(|e| e.to_string())?;
        }
        Ok(_) => {
            let _ = crate::repair_helper::send(&mut channel, 3, b"Drive data exceeded limit");
        }
        Err(e) => {
            let _ = crate::repair_helper::send(&mut channel, 3, e.as_bytes());
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_nvme_health_and_rejects_empty_or_truncated() {
        let mut b = vec![0u8; 560];
        for (i, v) in [(0, 48), (4, 48), (8, 3), (12, 2), (24, 40), (28, 512)] {
            set_u32(&mut b, i, v);
        }
        assert!(nvme_log(&b).is_none());
        b[48] = 4;
        b[49..51].copy_from_slice(&313u16.to_le_bytes());
        b[51] = 98;
        b[52] = 10;
        b[53] = 12;
        let v = nvme_log(&b).unwrap();
        assert_eq!(v["critical_warning"], 4);
        assert_eq!(v["wear"], 12);
        assert!((v["temperature"].as_f64().unwrap() - 39.85).abs() < 0.001);
        assert!(nvme_log(&b[..100]).is_none());
    }
    #[test]
    fn partial_temperature_capture_keeps_complete_records() {
        let data=b"{\"provider\":\"LibreHardwareMonitor\",\"status\":\"reading\",\"sensors\":[]}\n{\"provider\":\"Windows ACPI\",\"status\":\"reading\"";
        let records = parse_temperature_records(data);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["provider"], "LibreHardwareMonitor");
    }
    #[test]
    fn validated_temperature_descriptor() {
        let mut b = vec![0u8; 40];
        set_u32(&mut b, 4, 40);
        b[12] = 1;
        b[26..28].copy_from_slice(&41i16.to_le_bytes());
        assert_eq!(temperature_descriptor(&b), Some(41));
        b[12] = 2;
        assert_eq!(temperature_descriptor(&b), None);
    }
    #[test]
    fn documented_wddm_layout() {
        assert_eq!(std::mem::size_of::<PerfData>(), 64);
        assert_eq!(std::mem::size_of::<AdapterInfo>(), 20);
    }
}
