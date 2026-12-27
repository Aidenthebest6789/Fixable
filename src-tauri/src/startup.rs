use crate::windows;
use serde::Serialize;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
static NEXT_STARTUP_ID: AtomicUsize = AtomicUsize::new(1);
use tauri::State;
use winreg::{enums::*, RegKey};
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const BACKUP: &str = r"Software\Fixable\DisabledStartup\Run";
#[derive(Serialize)]
pub struct StartupEntry {
    id: usize,
    name: String,
    command: String,
    scope: String,
    enabled: bool,
    editable: bool,
}
#[derive(Clone)]
struct Ref {
    id: usize,
    value_bytes: Vec<u8>,
    value_type: RegType,
    scope: String,
    name: String,
    enabled: bool,
}
#[derive(Default)]
pub struct StartupState {
    refs: Mutex<Vec<Ref>>,
    action: Mutex<()>,
}
fn root(scope: &str) -> Result<(RegKey, u32), String> {
    match scope {
        "Current user" => Ok((RegKey::predef(HKEY_CURRENT_USER), 0)),
        "All users (64-bit)" => Ok((RegKey::predef(HKEY_LOCAL_MACHINE), KEY_WOW64_64KEY)),
        "All users (32-bit)" => Ok((RegKey::predef(HKEY_LOCAL_MACHINE), KEY_WOW64_32KEY)),
        _ => Err("Unknown startup scope".into()),
    }
}
fn collect() -> (Vec<StartupEntry>, Vec<Ref>) {
    let mut rows = vec![];
    let mut refs = vec![];
    for scope in ["Current user", "All users (64-bit)", "All users (32-bit)"] {
        let Ok((hive, view)) = root(scope) else {
            continue;
        };
        for (path, enabled) in [(RUN, true), (BACKUP, false)] {
            if let Ok(key) = hive.open_subkey_with_flags(path, KEY_READ | view) {
                for (name, value) in key.enum_values().flatten() {
                    if name.is_empty() {
                        continue;
                    }
                    let command = if matches!(value.vtype, REG_SZ | REG_EXPAND_SZ) {
                        key.get_value::<String, _>(&name)
                            .unwrap_or_else(|_| "Unreadable command".into())
                    } else {
                        "Unsupported registry value type".into()
                    };
                    let editable = scope == "Current user" && matches!(value.vtype, REG_SZ | REG_EXPAND_SZ);
                    let id = NEXT_STARTUP_ID.fetch_add(1, Ordering::Relaxed);
                    refs.push(Ref {
                        id,
                        value_bytes: value.bytes,
                        value_type: value.vtype,
                        scope: scope.into(),
                        name: name.clone(),
                        enabled,
                    });
                    rows.push(StartupEntry {
                        id,
                        name,
                        command,
                        scope: scope.into(),
                        enabled,
                        editable,
                    });
                }
            }
        }
    }
    // List startup shortcuts without dereferencing or executing them.
    for (base, scope) in [
        (std::env::var_os("APPDATA"), "Current-user Startup folder"),
        (std::env::var_os("PROGRAMDATA"), "All-users Startup folder"),
    ] {
        if let Some(base) = base {
            let p = std::path::PathBuf::from(base)
                .join(r"Microsoft\Windows\Start Menu\Programs\Startup");
            if let Ok(ds) = std::fs::read_dir(p) {
                for d in ds.flatten() {
                    if d.file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case("desktop.ini")
                    {
                        continue;
                    }
                    rows.push(StartupEntry {
                        id: usize::MAX,
                        name: d.file_name().to_string_lossy().into_owned(),
                        command: d.path().to_string_lossy().into_owned(),
                        scope: scope.into(),
                        enabled: true,
                        editable: false,
                    });
                }
            }
        }
    }
    rows.sort_by_key(|r| r.name.to_lowercase());
    (rows, refs)
}
#[tauri::command]
pub async fn startup_list(
    state: State<'_, Arc<StartupState>>,
) -> Result<Vec<StartupEntry>, String> {
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _g = s.action.lock().unwrap();
        let (rows, refs) = collect();
        *s.refs.lock().unwrap() = refs;
        Ok(rows)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn toggle_startup(
    gate: State<'_, Arc<crate::operation_gate::OperationGate>>,
    state: State<'_, Arc<StartupState>>,
    id: usize,
    enable: bool,
    confirmed: bool,
) -> Result<(), String> {
    if !confirmed {
        return Err("Confirmation required".into());
    }
    let s = state.inner().clone();
    let permit = gate.inner().work()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let _g = s.action.lock().unwrap();
        let item = s
            .refs
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or("Refresh the startup list")?;
        if enable == item.enabled {
            return Err("Entry already in requested state".into());
        }
        if item.scope != "Current user" {return Err("Manage machine-wide startup entries in Windows Settings.".into());}
        let (hive, view) = root(&item.scope)?;
        let (source, target) = if enable { (BACKUP, RUN) } else { (RUN, BACKUP) };
        let from = hive
            .open_subkey_with_flags(source, KEY_READ | KEY_WRITE | view)
            .map_err(|e| e.to_string())?;
        let value = from.get_raw_value(&item.name).map_err(|e| e.to_string())?;
        if !matches!(value.vtype, REG_SZ | REG_EXPAND_SZ) {
            return Err("Unsupported registry value".into());
        }
        if value.bytes != item.value_bytes || value.vtype != item.value_type {
            return Err("Entry changed since preview; refresh the list.".into());
        }
        let (to, _) = hive
            .create_subkey_with_flags(target, KEY_READ | KEY_WRITE | view)
            .map_err(|e| e.to_string())?;
        match to.get_raw_value(&item.name) {
            Ok(_) => return Err("Destination already has this entry; no change made".into()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
        to.set_raw_value(&item.name, &value)
            .map_err(|e| e.to_string())?;
        if let Err(e) = from.delete_value(&item.name) {
            let rollback = to.delete_value(&item.name);
            return Err(format!(
                "Could not move startup entry: {e}; rollback: {rollback:?}"
            ));
        }
        s.refs.lock().unwrap().clear();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn open_startup_settings() -> Result<(), String> {
    windows::shell_open("ms-settings:startupapps")
}