//! Phase 0 controlled-process check: spawns a fixed, harmless system process (`PING.EXE` to
//! loopback, no user input), detects it through process snapshots and measures detection latency.

use super::tracker::{ProcessEvent, ProcessIdentity, ProcessTracker};
use crate::adapters::windows::process;
use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlledSessionReport {
    pub process: ProcessIdentity,
    pub poll_interval_ms: u64,
    pub start_detected_after_ms: u64,
    /// Time between the child's real exit (observed by a waiting thread) and tracker detection.
    pub exit_detected_after_ms: u64,
    /// Monotonic duration from start detection to exit detection.
    pub tracked_duration_ms: u64,
    pub started_at_utc_ms: i64,
    pub ended_at_utc_ms: i64,
}

pub fn run(ping_count: u32, poll_interval: Duration) -> Result<ControlledSessionReport, String> {
    let system_root = std::env::var_os("SystemRoot").ok_or("SystemRoot not set")?;
    let exe = PathBuf::from(system_root).join("System32").join("PING.EXE");
    let mut child = std::process::Command::new(&exe)
        .args(["-n", &ping_count.clamp(2, 30).to_string(), "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn {}: {e}", exe.display()))?;
    let child_pid = child.id();
    let spawned_at = Instant::now();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = child.wait();
        let _ = tx.send(Instant::now());
    });

    // Match on the child's PID plus the expected image path: the tracker still has to observe the
    // process in real snapshots, including creation time and full path resolution.
    let expected = exe.to_string_lossy().to_lowercase();
    let mut tracker = ProcessTracker::new(move |p: &ProcessIdentity| {
        p.pid == child_pid
            && p.exe_path
                .as_deref()
                .is_some_and(|x| x.to_lowercase() == expected)
    });
    let deadline = spawned_at + Duration::from_secs(60);
    let mut started: Option<(ProcessIdentity, Instant, i64)> = None;
    loop {
        if Instant::now() > deadline {
            return Err("timeout waiting for controlled process".into());
        }
        let snapshot = process::snapshot().map_err(|e| e.to_string())?;
        for event in tracker.update(&snapshot) {
            match event {
                ProcessEvent::Started(p) => started = Some((p, Instant::now(), now_utc_ms())),
                ProcessEvent::Exited(p) => {
                    let detected = Instant::now();
                    let (sp, start_instant, started_utc) =
                        started.take().ok_or("exit observed before start")?;
                    debug_assert_eq!(sp.pid, p.pid);
                    let real_exit = rx
                        .recv_timeout(Duration::from_secs(5))
                        .map_err(|e| e.to_string())?;
                    return Ok(ControlledSessionReport {
                        process: p,
                        poll_interval_ms: poll_interval.as_millis() as u64,
                        start_detected_after_ms: (start_instant - spawned_at).as_millis() as u64,
                        exit_detected_after_ms: detected
                            .saturating_duration_since(real_exit)
                            .as_millis() as u64,
                        tracked_duration_ms: (detected - start_instant).as_millis() as u64,
                        started_at_utc_ms: started_utc,
                        ended_at_utc_ms: now_utc_ms(),
                    });
                }
            }
        }
        std::thread::sleep(poll_interval);
    }
}

fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
