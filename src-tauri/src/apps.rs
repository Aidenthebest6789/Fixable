use crate::windows;
use serde::Serialize;
use std::collections::HashSet;
use winreg::{enums::*, RegKey};
#[derive(Serialize)]
pub struct InstalledApp {
    name: String,
    version: String,
    publisher: String,
    scope: String,
    estimated_bytes: Option<u64>,
    msi: Option<String>,
}
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
fn guid(x: &str) -> bool {
    x.len() == 38
        && x.starts_with('{')
        && x.ends_with('}')
        && x[1..37].split('-').map(|s| s.len()).collect::<Vec<_>>() == [8, 4, 4, 4, 12]
        && x[1..37].chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}
fn collect() -> Vec<InstalledApp> {
    let mut rows = vec![];
    let mut seen = HashSet::new();
    for (hive, view, scope) in [
        (HKEY_CURRENT_USER, 0, "Current user"),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY, "All users (64-bit)"),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, "All users (32-bit)"),
    ] {
        let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(UNINSTALL, KEY_READ | view)
        else {
            continue;
        };
        for name in key.enum_keys().flatten() {
            let Ok(k) = key.open_subkey_with_flags(&name, KEY_READ | view) else {
                continue;
            };
            if k.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 {
                continue;
            }
            let display = k.get_value::<String, _>("DisplayName").unwrap_or_default();
            if display.trim().is_empty() {
                continue;
            }
            let version = k
                .get_value::<String, _>("DisplayVersion")
                .unwrap_or_default();
            let publisher = k.get_value::<String, _>("Publisher").unwrap_or_default();
            if !seen.insert((display.clone(), version.clone(), scope)) {
                continue;
            }
            let msi = if scope.starts_with("All users")
                && guid(&name)
                && k.get_value::<u32, _>("WindowsInstaller").unwrap_or(0) == 1
            {
                Some(name)
            } else {
                None
            };
            rows.push(InstalledApp {
                name: display,
                version,
                publisher,
                scope: scope.into(),
                estimated_bytes: k
                    .get_value::<u32, _>("EstimatedSize")
                    .ok()
                    .map(|n| n as u64 * 1024),
                msi,
            });
        }
    }
    rows.sort_by_key(|r| r.name.to_lowercase());
    rows
}
#[tauri::command]
pub async fn installed_apps() -> Result<Vec<InstalledApp>, String> {
    tauri::async_runtime::spawn_blocking(collect)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn open_installed_apps() -> Result<(), String> {
    windows::shell_open("ms-settings:appsfeatures")
}
#[tauri::command]
pub async fn open_msi_uninstaller(
    gate: tauri::State<'_, std::sync::Arc<crate::operation_gate::OperationGate>>,
    product: String,
    confirmed: bool,
) -> Result<(), String> {
    if !confirmed || !guid(&product) {
        return Err("Invalid or unconfirmed MSI product".into());
    }
    let permit = gate.inner().work()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        if !collect()
            .iter()
            .any(|a| a.msi.as_deref() == Some(product.as_str()))
        {
            return Err("Product no longer listed".into());
        }
        // Only a Windows Installer product GUID, not any executable/string taken from the registry.
        windows::command("msiexec.exe")?
            .args(["/x", &product, "/norestart"])
            .status()
            .map_err(|e| e.to_string())
            .and_then(|status| match status.code() {
                Some(0 | 1602 | 1641 | 3010) => Ok(()),
                _ => Err(format!("Windows Installer exited with {status}")),
            })
    })
    .await
    .map_err(|e| e.to_string())?
}
