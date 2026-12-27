mod apps;
mod cleanup;
mod cleanup_policy;
mod dashboard;
mod elevation;
mod hardware;
mod hardware_health;
mod operation_gate;
mod processes;
mod repair_helper;
mod startup;
mod tools;
mod update_policy;
mod update_signature;
mod updates;
mod windows;
use std::sync::Arc;
use tauri::{Emitter, Manager};
fn local_navigation(url: &tauri::Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            (url.scheme(), url.host_str()),
            ("http" | "https", Some("tauri.localhost")) | ("tauri", Some("localhost"))
        )
}
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let config = app.config().app.windows.first().ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "Main window configuration missing",
                )
            })?;
            tauri::WebviewWindowBuilder::from_config(app, config)?
                .on_navigation(local_navigation)
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()?;
            Ok(())
        })
        .manage(Arc::new(operation_gate::OperationGate::default()))
        .manage(Arc::new(dashboard::Monitor::new()))
        .manage(Arc::new(hardware::HardwareCache::default()))
        .manage(Arc::new(hardware_health::HealthGate::default()))
        .manage(Arc::new(hardware::ExtraMonitor::default()))
        .manage(Arc::new(cleanup::ScanState::default()))
        .manage(Arc::new(startup::StartupState::default()))
        .manage(Arc::new(tools::RepairState::default()))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                if window
                    .state::<Arc<operation_gate::OperationGate>>()
                    .updating()
                {
                    api.prevent_close();
                    let _ = window.emit("update-close-blocked", ());
                } else if window.state::<Arc<tools::RepairState>>().running() {
                    api.prevent_close();
                    let _ = window.emit("repair-close-blocked", ());
                } else {
                    window
                        .state::<Arc<updates::UpdateState>>()
                        .discard_prepared();
                    if let Some(overlay) = window
                        .app_handle()
                        .get_webview_window("performance-overlay")
                    {
                        let _ = overlay.close();
                    }
                }
            }
        })
        .manage(Arc::new(updates::UpdateState::default()))
        .invoke_handler(tauri::generate_handler![
            dashboard::dashboard,
            dashboard::dashboard_io,
            hardware::hardware_overview,
            hardware_health::hardware_temperatures,
            hardware_health::hardware_drives,
            hardware_health::hardware_drives_admin,
            hardware::network_state,
            hardware::performance_extra,
            hardware::open_website,
            hardware::set_overlay,
            cleanup::storage_folders,
            cleanup::start_scan,
            cleanup::scan_progress,
            cleanup::scan_results,
            cleanup::cancel_scan,
            cleanup::delete_selected,
            cleanup::recycle_preview,
            cleanup::open_recycle,
            startup::startup_list,
            startup::toggle_startup,
            startup::open_startup_settings,
            processes::process_list,
            processes::end_process,
            apps::installed_apps,
            apps::open_installed_apps,
            apps::open_msi_uninstaller,
            tools::repair_start,
            tools::repair_status,
            tools::export_sfc_results,
            tools::open_tool,
            updates::get_update_info,
            updates::check_update,
            updates::set_auto_install,
            updates::download_update,
            updates::install_update,
            updates::update_progress
        ])
        .run(tauri::generate_context!())
        .expect("Fixable could not start");
}
/// Headless, allowlisted UAC entry points. Neither exposes a shell or runs the WebView.
pub fn run_helper(args: &[std::ffi::OsString]) -> Result<(), String> {
    if !elevation::is_elevated().map_err(|e| e.to_string())? {
        return Err("Windows did not grant administrator permissions.".into());
    }
    match args.first().and_then(|a| a.to_str()) {
        Some("--fixable-repair-helper") => tools::run_elevated_repair(args),
        Some("--fixable-update-helper") => updates::run_elevated_update(args),
        Some("--fixable-drive-health-helper") => hardware_health::run_elevated_drive_check(args),
        _ => Err("Unknown helper operation".into()),
    }
}

pub fn ui_is_elevated() -> Result<bool, String> {
    elevation::is_elevated().map_err(|e| e.to_string())
}

pub fn run_disk_probe() -> Result<(), String> {
    hardware_health::run_disk_probe()
}
