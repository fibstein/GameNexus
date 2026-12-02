//! Game Control Center — Phase 0 technical PoC.

pub mod adapters;
mod commands;
pub mod core;
pub mod database;
pub mod modules;

use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub data_dir: PathBuf,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Spec §6: %LOCALAPPDATA%\GameControlCenter\
            let data_dir = app.path().local_data_dir()?.join("GameControlCenter");
            std::fs::create_dir_all(&data_dir)?;
            let db = database::open(&data_dir.join("gcc.db"))?;
            app.manage(AppState {
                db: Mutex::new(db),
                data_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_poc_info,
            commands::scan_steam,
            commands::list_sessions,
            commands::evaluate_synthetic_trace,
            commands::get_hardware_inventory,
            commands::sample_utilization,
            commands::list_monitors,
            commands::run_controlled_session,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
