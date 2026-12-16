pub mod contracts;
pub mod telemetry;

use tauri::{Emitter, Manager};

use crate::telemetry::service::{
    TelemetryService, telemetry_get_snapshot, telemetry_get_status, telemetry_start,
    telemetry_stop, telemetry_update_config,
};

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let telemetry_service = TelemetryService::new();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(telemetry_service)
        .setup(|app| {
            let default_cfg = crate::contracts::telemetry::TelemetryConfig::default();
            if default_cfg.auto_start {
                let handle = app.handle().clone();
                let service = app.state::<TelemetryService>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = service.start(&handle, None).await {
                        let _ = handle.emit(
                            crate::contracts::telemetry::events::TELEMETRY_ERROR,
                            &err,
                        );
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            telemetry_get_status,
            telemetry_get_snapshot,
            telemetry_start,
            telemetry_stop,
            telemetry_update_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
