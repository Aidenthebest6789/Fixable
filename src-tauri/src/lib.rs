mod apps;
mod cleanup;
mod cleanup_policy;
mod dashboard;
mod operation_gate;
mod processes;
mod startup;
mod tools;
mod update_policy;
mod updates;
mod windows;
use std::sync::Arc;
use tauri::{Emitter, Manager};
pub fn run() {
    tauri::Builder::default()
        .manage(Arc::new(operation_gate::OperationGate::default()))
        .manage(Arc::new(dashboard::Monitor::new()))
        .manage(Arc::new(cleanup::ScanState::default()))
        .manage(Arc::new(startup::StartupState::default()))
        .manage(Arc::new(tools::RepairState::default()))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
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
                    window.state::<Arc<updates::UpdateState>>().discard_prepared();
                }
            }
        })
        .manage(Arc::new(updates::UpdateState::default()))
        .invoke_handler(tauri::generate_handler![
            dashboard::dashboard,
            dashboard::dashboard_io,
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