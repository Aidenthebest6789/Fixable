// CPU/RAM are sampled independently from the slower volume and network queries.
// Only Windows' current statistics are read; no processes, files or logs are scanned.
use serde::Serialize;
use std::{
    mem::size_of,
    ptr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use sysinfo::{Disks, Networks, System};
use tauri::{State, WebviewWindow};

const MIN_CPU_WINDOW: Duration = Duration::from_millis(200);
const MAX_CPU_WINDOW: Duration = Duration::from_secs(3);

#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}
impl FileTime {
    fn ticks(&self) -> u64 {
        (u64::from(self.high) << 32) | u64::from(self.low)
    }
}

#[repr(C)]
#[derive(Default)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    fn GetActiveProcessorGroupCount() -> u16;
}

// On machines with multiple processor groups GetSystemTimes only covers the
// calling thread's group. Use the system-wide Processor Information counter.
#[repr(C)]
struct PdhValue {
    status: u32,
    double_value: f64,
}
#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(source: *const u16, user_data: usize, query: *mut usize) -> i32;
    fn PdhAddEnglishCounterW(
        query: usize,
        path: *const u16,
        user_data: usize,
        counter: *mut usize,
    ) -> i32;
    fn PdhCollectQueryData(query: usize) -> i32;
    fn PdhGetFormattedCounterValue(
        counter: usize,
        format: u32,
        kind: *mut u32,
        value: *mut PdhValue,
    ) -> i32;
    fn PdhCloseQuery(query: usize) -> i32;
}

#[derive(Clone, Copy)]
struct CpuTimes {
    idle: u64,
    kernel: u64,
    user: u64,
}

fn system_times() -> Option<CpuTimes> {
    let (mut idle, mut kernel, mut user) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    // SAFETY: the output pointers refer to correctly sized writable FILETIMEs.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    Some(CpuTimes {
        idle: idle.ticks(),
        kernel: kernel.ticks(),
        user: user.ticks(),
    })
}

fn cpu_usage(previous: CpuTimes, current: CpuTimes) -> Option<f64> {
    let idle = current.idle.checked_sub(previous.idle)?;
    let kernel = current.kernel.checked_sub(previous.kernel)?;
    let user = current.user.checked_sub(previous.user)?;
    // Windows includes idle time in kernel time. Do not add it a second time.
    let total = kernel.checked_add(user)?;
    if total == 0 {
        return None;
    }
    let busy = total.checked_sub(idle)?;
    Some(100.0 * busy as f64 / total as f64)
}

#[derive(Clone, Serialize)]
pub struct PhysicalMemory {
    used: u64,
    total: u64,
}
fn physical_memory() -> Option<PhysicalMemory> {
    let mut status = MemoryStatusEx {
        length: size_of::<MemoryStatusEx>() as u32,
        ..Default::default()
    };
    // SAFETY: initialized MEMORYSTATUSEX with dwLength set as required.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 || status.total_phys == 0 {
        return None;
    }
    Some(PhysicalMemory {
        used: status.total_phys.checked_sub(status.avail_phys)?,
        total: status.total_phys,
    })
}

struct GroupCounter {
    query: usize,
    counter: usize,
    last: Option<Instant>,
}
impl GroupCounter {
    fn new() -> Option<Self> {
        let mut query = 0;
        let mut counter = 0;
        let path: Vec<u16> = r"\Processor Information(_Total)\% Processor Time"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: opaque PDH handles and a NUL-terminated UTF-16 counter path.
        unsafe {
            if PdhOpenQueryW(ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
        }
        Some(Self {
            query,
            counter,
            last: None,
        })
    }
    fn sample(&mut self) -> (Option<f64>, &'static str) {
        let now = Instant::now();
        let elapsed = self.last.map(|last| now.duration_since(last));
        if elapsed.is_some_and(|d| d < MIN_CPU_WINDOW) {
            return (None, "sampling");
        }
        // SAFETY: query is valid for the lifetime of this object; the mutex
        // enclosing FastMonitor serializes access even across worker threads.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            self.last = None;
            return (None, "unavailable");
        }
        self.last = Some(now);
        if !elapsed.is_some_and(|d| d <= MAX_CPU_WINDOW) {
            return (None, "sampling");
        }
        let mut value = PdhValue {
            status: 0,
            double_value: 0.0,
        };
        // PDH_FMT_DOUBLE = 0x200. Only valid/new data is displayed.
        if unsafe { PdhGetFormattedCounterValue(self.counter, 0x200, ptr::null_mut(), &mut value) }
            != 0
            || !matches!(value.status, 0 | 1)
            || !value.double_value.is_finite()
            || !(0.0..=100.0).contains(&value.double_value)
        {
            return (None, "unavailable");
        }
        (Some(value.double_value), "live")
    }
}
impl Drop for GroupCounter {
    fn drop(&mut self) {
        // SAFETY: owns this query and its counter; close exactly once.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

struct FastMonitor {
    previous: Option<(Instant, CpuTimes)>,
    multi_group: bool,
    group_counter: Option<GroupCounter>,
    group_attempt: Option<Instant>,
    cached: Option<(Instant, Option<f64>, &'static str)>,
}
impl FastMonitor {
    fn new() -> Self {
        Self {
            previous: None,
            // SAFETY: no pointer arguments or initialization required.
            multi_group: unsafe { GetActiveProcessorGroupCount() } > 1,
            group_counter: None,
            group_attempt: None,
            cached: None,
        }
    }
    fn cpu(&mut self) -> (Option<f64>, &'static str) {
        if self.multi_group {
            if self.group_counter.is_none()
                && self
                    .group_attempt
                    .map_or(true, |last| last.elapsed() >= Duration::from_secs(5))
            {
                self.group_attempt = Some(Instant::now());
                self.group_counter = GroupCounter::new();
            }
            return self
                .group_counter
                .as_mut()
                .map_or((None, "unavailable"), GroupCounter::sample);
        }
        let now = Instant::now();
        let Some(current) = system_times() else {
            self.previous = None;
            return (None, "unavailable");
        };
        if self
            .previous
            .is_some_and(|(last, _)| now.duration_since(last) < MIN_CPU_WINDOW)
        {
            return (None, "sampling");
        }
        let old = self.previous.replace((now, current));
        let value = old
            .filter(|(last, _)| now.duration_since(*last) <= MAX_CPU_WINDOW)
            .and_then(|(_, previous)| cpu_usage(previous, current));
        (value, if value.is_some() { "live" } else { "sampling" })
    }
    fn reset(&mut self) {
        self.previous = None;
        self.cached = None;
        if let Some(counter) = &mut self.group_counter {
            counter.last = None;
        }
    }
    fn sample(&mut self) -> PerformanceSnapshot {
        let (cpu, cpu_status) =
            if let Some((_, v, s)) = self.cached.filter(|(t, _, _)| t.elapsed() < MIN_CPU_WINDOW) {
                (v, s)
            } else {
                let (v, s) = self.cpu();
                self.cached = Some((Instant::now(), v, s));
                (v, s)
            };
        PerformanceSnapshot {
            cpu,
            cpu_status,
            memory: physical_memory(),
        }
    }
}

#[derive(Serialize)]
pub struct PerformanceSnapshot {
    cpu: Option<f64>,
    cpu_status: &'static str,
    memory: Option<PhysicalMemory>,
}

#[derive(Clone, Serialize)]
pub struct Drive {
    name: String,
    total: u64,
    free: u64,
    read_rate: f64,
    write_rate: f64,
}
#[derive(Clone, Serialize)]
struct NetRate {
    name: String,
    rx: f64,
    tx: f64,
}
#[derive(Clone, Serialize)]
pub struct IoSnapshot {
    interfaces: Vec<NetRate>,
    rx: f64,
    tx: f64,
    disks: Vec<Drive>,
    os: String,
    io_fresh: bool,
}
struct IoMonitor {
    nets: Networks,
    disks: Disks,
    last: Option<Instant>,
    last_disks: Option<Instant>,
    cached: Option<IoSnapshot>,
}
impl IoMonitor {
    fn new() -> Self {
        Self {
            nets: Networks::new(),
            disks: Disks::new(),
            last: None,
            last_disks: None,
            cached: None,
        }
    }
    fn sample(&mut self) -> IoSnapshot {
        let now = Instant::now();
        let elapsed = self.last.map(|last| now.duration_since(last));
        // A quick page revisit should not force a repeated volume enumeration.
        if elapsed.is_some_and(|d| d < Duration::from_millis(800)) {
            if let Some(cached) = &self.cached {
                return cached.clone();
            }
        }
        self.nets.refresh(true);
        let refresh_disks = self
            .last_disks
            .map_or(true, |last| last.elapsed() >= Duration::from_secs(5));
        let disk_seconds = self
            .last_disks
            .map_or(5.0, |last| last.elapsed().as_secs_f64())
            .max(0.25);
        if refresh_disks {
            self.disks.refresh(true);
            self.last_disks = Some(now);
        }
        self.last = Some(now);
        let seconds = elapsed.map_or(1.0, |d| d.as_secs_f64()).max(0.25);
        let (rx, tx) = self.nets.iter().fold((0u64, 0u64), |(rx, tx), (_, n)| {
            (
                rx.saturating_add(n.received()),
                tx.saturating_add(n.transmitted()),
            )
        });
        let snapshot = IoSnapshot {
            interfaces: self
                .nets
                .iter()
                .map(|(name, net)| NetRate {
                    name: name.to_string(),
                    rx: net.received() as f64 / seconds,
                    tx: net.transmitted() as f64 / seconds,
                })
                .collect(),
            rx: rx as f64 / seconds,
            tx: tx as f64 / seconds,
            disks: if !refresh_disks {
                self.cached
                    .as_ref()
                    .map(|s| s.disks.clone())
                    .unwrap_or_default()
            } else {
                self.disks
                    .list()
                    .iter()
                    .map(|d| Drive {
                        name: d.mount_point().to_string_lossy().into_owned(),
                        total: d.total_space(),
                        free: d.available_space(),
                        read_rate: d.usage().read_bytes as f64 / disk_seconds,
                        write_rate: d.usage().written_bytes as f64 / disk_seconds,
                    })
                    .collect()
            },
            os: self
                .cached
                .as_ref()
                .map(|s| s.os.clone())
                .unwrap_or_else(|| System::long_os_version().unwrap_or_else(|| "Windows".into())),
            io_fresh: elapsed.is_some_and(|d| d <= Duration::from_secs(15)),
        };
        self.cached = Some(snapshot.clone());
        snapshot
    }
}

pub struct Monitor {
    fast: Mutex<FastMonitor>,
    io: Mutex<IoMonitor>,
}
impl Monitor {
    pub fn new() -> Self {
        Self {
            fast: Mutex::new(FastMonitor::new()),
            io: Mutex::new(IoMonitor::new()),
        }
    }
}

#[tauri::command]
pub async fn dashboard(
    window: WebviewWindow,
    state: State<'_, Arc<Monitor>>,
    reset: bool,
) -> Result<Option<PerformanceSnapshot>, String> {
    if window.is_minimized().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let monitor = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut fast = monitor
            .fast
            .lock()
            .map_err(|_| "Performance monitor unavailable".to_string())?;
        if reset {
            fast.reset();
        }
        Ok(Some(fast.sample()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn dashboard_io(
    window: WebviewWindow,
    state: State<'_, Arc<Monitor>>,
) -> Result<Option<IoSnapshot>, String> {
    if window.is_minimized().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let monitor = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut io = monitor
            .io
            .lock()
            .map_err(|_| "Storage monitor unavailable".to_string())?;
        Ok(Some(io.sample()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn times(idle: u64, kernel: u64, user: u64) -> CpuTimes {
        CpuTimes { idle, kernel, user }
    }
    #[test]
    fn cpu_uses_deltas_and_subtracts_idle_once() {
        let old = times(100, 200, 100);
        assert_eq!(cpu_usage(old, times(160, 280, 120)), Some(40.0));
        assert_eq!(cpu_usage(old, times(200, 300, 100)), Some(0.0));
        assert_eq!(cpu_usage(old, times(100, 270, 130)), Some(100.0));
    }
    #[test]
    fn cpu_rejects_invalid_or_empty_measurements() {
        let old = times(100, 200, 100);
        assert_eq!(cpu_usage(old, old), None);
        assert_eq!(cpu_usage(old, times(99, 210, 110)), None);
        assert_eq!(cpu_usage(old, times(150, 210, 110)), None);
    }
    #[test]
    fn win32_ffi_layouts_match() {
        assert_eq!(size_of::<FileTime>(), 8);
        assert_eq!(size_of::<MemoryStatusEx>(), 64);
        assert_eq!(size_of::<PdhValue>(), 16);
    }
}
