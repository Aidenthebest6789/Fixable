use serde::Serialize;
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use sysinfo::{Disks, Networks, System};
use tauri::{State, WebviewWindow};

pub struct Monitor {
    system: System,
    nets: Networks,
    disks: Disks,
    last: Instant,
    os: Option<String>,
}
impl Monitor {
    pub fn new() -> Self {
        Self {
            system: System::new(),
            nets: Networks::new(),
            disks: Disks::new(),
            last: Instant::now(),
            os: None,
        }
    }
    fn sample(&mut self) -> Snapshot {
        let elapsed = self.last.elapsed().as_secs_f64().max(0.25);
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.nets.refresh(true);
        self.disks.refresh(true);
        self.last = Instant::now();
        let (rx, tx) = self.nets.iter().fold((0u64, 0u64), |(r, t), (_, n)| {
            (
                r.saturating_add(n.received()),
                t.saturating_add(n.transmitted()),
            )
        });
        let disks: Vec<Drive> = self
            .disks
            .list()
            .iter()
            .map(|d| Drive {
                name: d.mount_point().to_string_lossy().into_owned(),
                total: d.total_space(),
                free: d.available_space(),
                read_rate: d.usage().read_bytes as f64 / elapsed,
                write_rate: d.usage().written_bytes as f64 / elapsed,
            })
            .collect();
        Snapshot {
            cpu: self.system.global_cpu_usage(),
            memory_used: self.system.used_memory(),
            memory_total: self.system.total_memory(),
            rx: rx as f64 / elapsed,
            tx: tx as f64 / elapsed,
            disks,
            os: self
                .os
                .get_or_insert_with(|| {
                    System::long_os_version().unwrap_or_else(|| "Windows".into())
                })
                .clone(),
            fresh: elapsed <= 10.0,
        }
    }
}
#[derive(Serialize)]
pub struct Drive {
    name: String,
    total: u64,
    free: u64,
    read_rate: f64,
    write_rate: f64,
}
#[derive(Serialize)]
pub struct Snapshot {
    cpu: f32,
    memory_used: u64,
    memory_total: u64,
    rx: f64,
    tx: f64,
    disks: Vec<Drive>,
    os: String,
    fresh: bool,
}
#[tauri::command]
pub async fn dashboard(
    window: WebviewWindow,
    state: State<'_, Arc<Mutex<Monitor>>>,
) -> Result<Snapshot, String> {
    if window.is_minimized().unwrap_or(true) {
        return Err("Monitoring paused".into());
    }
    let monitor = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut m = monitor
            .lock()
            .map_err(|_| "Monitor unavailable".to_string())?;
        Ok(m.sample())
    })
    .await
    .map_err(|e| e.to_string())?
}
