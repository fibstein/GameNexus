//! Phase 0 diagnostic IPC commands. All are read-only except `run_controlled_session`, which only
//! spawns a fixed loopback ping and writes the resulting session to GCC's own database.
//! No command accepts paths, executables or arguments from the frontend.

use crate::AppState;
use crate::core::policy::{ActionKind, GamePolicy, GlobalPolicy, PolicyGuard};
use crate::database::{self, SessionRecord};
use crate::modules::advisor::stability::{
    self, Evaluation, FpsCap, RunConditions, StabilityCriteria,
};
use serde::{Deserialize, Serialize};
use tauri::State;

type CmdResult<T> = Result<T, String>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PocInfo {
    pub platform: &'static str,
    pub app_version: &'static str,
    pub schema_version: usize,
    pub data_dir: String,
    /// Result of asking the policy guard, with default settings, for every action kind.
    pub default_policy_decisions: Vec<(ActionKind, String)>,
}

#[tauri::command]
pub fn get_poc_info(state: State<'_, AppState>) -> CmdResult<PocInfo> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let (global, game) = (GlobalPolicy::default(), GamePolicy::default());
    let decisions = [
        ActionKind::PowerPlan,
        ActionKind::ProcessPriority,
        ActionKind::CloseApplication,
        ActionKind::GraphicsConfigEdit,
        ActionKind::WindowPlacement,
        ActionKind::DisplayMode,
    ]
    .into_iter()
    .map(|a| {
        let d = match PolicyGuard::check(&global, &game, a) {
            Ok(_) => "ALLOWED".to_owned(),
            Err(e) => format!("DENIED: {e}"),
        };
        (a, d)
    })
    .collect();
    Ok(PocInfo {
        platform: std::env::consts::OS,
        app_version: env!("CARGO_PKG_VERSION"),
        schema_version: database::schema_version(&conn).map_err(|e| e.to_string())?,
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        default_policy_decisions: decisions,
    })
}

#[tauri::command]
pub async fn scan_steam() -> CmdResult<crate::adapters::platforms::steam::ScanResult> {
    use crate::adapters::platforms::steam;
    blocking(|| {
        let root = steam::find_steam_root().map_err(|e| e.to_string())?;
        steam::scan(&root).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub fn list_sessions(state: State<'_, AppState>) -> CmdResult<Vec<SessionRecord>> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    database::list_sessions(&conn, 50).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyntheticTrace {
    Steady,
    Stutter,
}

/// Evaluates a deterministic synthetic trace generated server-side (no real capture yet).
#[tauri::command]
pub fn evaluate_synthetic_trace(kind: SyntheticTrace, target_fps: f64) -> CmdResult<Evaluation> {
    let (base, spike, every) = match kind {
        SyntheticTrace::Steady => (7.0, 0.0, 0),
        SyntheticTrace::Stutter => (12.0, 60.0, 20),
    };
    let mut frames = Vec::new();
    let mut elapsed = 0.0;
    while elapsed < 70_000.0 {
        let t = if every > 0 && (frames.len() + 1) % every == 0 {
            spike
        } else {
            base
        };
        frames.push(t);
        elapsed += t;
    }
    let conditions = RunConditions {
        fps_cap: FpsCap::Off,
        vsync: Some(false),
        frame_generation: Some(false),
    };
    stability::evaluate(
        &frames,
        target_fps,
        &conditions,
        &StabilityCriteria::default(),
    )
    .map_err(|e| e.to_string())
}

#[cfg(windows)]
mod windows_commands {
    use super::*;
    use crate::adapters::windows::{displays, hardware};
    use crate::modules::sessions::controlled;
    use std::time::Duration;

    #[tauri::command]
    pub async fn get_hardware_inventory() -> CmdResult<hardware::HardwareInventory> {
        blocking(|| Ok(hardware::inventory())).await
    }

    #[tauri::command]
    pub async fn sample_utilization() -> CmdResult<hardware::UtilizationSample> {
        blocking(|| Ok(hardware::sample_utilization(Duration::from_secs(1)))).await
    }

    #[tauri::command]
    pub async fn list_monitors() -> CmdResult<Vec<displays::MonitorInfo>> {
        blocking(displays::enumerate).await
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ControlledSessionResult {
        pub session_id: i64,
        pub report: controlled::ControlledSessionReport,
    }

    #[tauri::command]
    pub async fn run_controlled_session(
        state: State<'_, AppState>,
    ) -> CmdResult<ControlledSessionResult> {
        let report = blocking(|| controlled::run(4, Duration::from_millis(500))).await?;
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let session_id = database::insert_completed_session(
            &conn,
            &database::NewCompletedSession {
                source: "GCC",
                pid: report.process.pid,
                process_created_at: report.process.created_at,
                exe_path: report.process.exe_path.as_deref(),
                started_at_utc_ms: report.started_at_utc_ms,
                ended_at_utc_ms: report.ended_at_utc_ms,
                duration_ms: report.tracked_duration_ms as i64,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(ControlledSessionResult { session_id, report })
    }
}

#[cfg(not(windows))]
mod windows_commands {
    use super::*;
    const UNSUPPORTED: &str = "Windows-only integration; not available on this platform";

    #[tauri::command]
    pub fn get_hardware_inventory() -> CmdResult<()> {
        Err(UNSUPPORTED.into())
    }
    #[tauri::command]
    pub fn sample_utilization() -> CmdResult<()> {
        Err(UNSUPPORTED.into())
    }
    #[tauri::command]
    pub fn list_monitors() -> CmdResult<()> {
        Err(UNSUPPORTED.into())
    }
    #[tauri::command]
    pub fn run_controlled_session(_state: State<'_, AppState>) -> CmdResult<()> {
        Err(UNSUPPORTED.into())
    }
}

pub use windows_commands::*;

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}
