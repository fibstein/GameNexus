//! Windows-only read-only adapter checks. Run with `cargo test --test windows_adapters -- --nocapture`
//! to print the collected JSON as validation evidence. Assertions only check structural facts
//! that must hold on any machine; values are hardware-dependent and only printed.
#![cfg(windows)]

use gcc_lib::adapters::windows::{displays, hardware, process};
use gcc_lib::modules::sessions::controlled;
use std::time::Duration;

fn print_json<T: serde::Serialize>(label: &str, value: &T) {
    println!(
        "--- {label} ---\n{}",
        serde_json::to_string_pretty(value).unwrap()
    );
}

#[test]
fn snapshot_contains_current_process_with_identity() {
    let me = std::process::id();
    let snapshot = process::snapshot().unwrap();
    let current = snapshot
        .iter()
        .find(|p| p.pid == me)
        .expect("current process in snapshot");
    assert!(current.created_at.is_some());
    let exe = std::env::current_exe().unwrap();
    assert_eq!(
        current.exe_path.as_deref().map(str::to_lowercase),
        Some(exe.to_string_lossy().to_lowercase())
    );
    let opened = snapshot.iter().filter(|p| p.exe_path.is_some()).count();
    println!(
        "processes: {} total, {} with resolved path (unelevated: {})",
        snapshot.len(),
        opened,
        !is_elevated_hint()
    );
}

#[test]
fn controlled_process_start_and_exit_are_detected() {
    let report = controlled::run(4, Duration::from_millis(500)).unwrap();
    print_json("controlled session", &report);
    assert!(
        report.start_detected_after_ms <= 5_000,
        "start detection > 5 s"
    );
    assert!(
        report.exit_detected_after_ms <= 5_000,
        "exit detection > 5 s"
    );
    assert!(report.tracked_duration_ms >= 1_000);
}

#[test]
fn hardware_inventory_reports_missing_values_as_null() {
    let inv = hardware::inventory();
    print_json("hardware inventory", &inv);
    assert!(inv.cpu_logical_processors.is_some());
    assert!(inv.ram_total_bytes.is_some());
    let util = hardware::sample_utilization(Duration::from_secs(1));
    print_json("utilization sample", &util);
}

#[test]
fn monitor_enumeration_is_read_only_and_does_not_fail() {
    let monitors = displays::enumerate().unwrap();
    print_json("monitors", &monitors);
    assert!(monitors.iter().filter(|m| m.is_primary).count() <= 1);
}

/// Best-effort hint only, used for printing context.
fn is_elevated_hint() -> bool {
    std::process::Command::new("net")
        .arg("session")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
