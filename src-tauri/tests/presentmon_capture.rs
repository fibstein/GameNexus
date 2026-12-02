//! Parses a real PresentMon CSV capture and prints frame metrics (manual procedure M3).
//!   PRESENTMON_CSV=C:\path\capture.csv cargo test --test presentmon_capture -- --ignored --nocapture
//! Metrics are computed from MsBetweenPresents (presented frames) and, separately, from
//! MsBetweenDisplayChange (displayed frames). Frame provenance stays unknown unless FrameType exists.

use gcc_lib::adapters::external::presentmon::parse_csv;
use gcc_lib::modules::advisor::stability::compute_metrics;
use std::collections::BTreeMap;

#[test]
#[ignore = "needs PRESENTMON_CSV from a real capture"]
fn real_capture_parses_and_reports_metrics() {
    let path = std::env::var("PRESENTMON_CSV").expect("set PRESENTMON_CSV");
    let frames = parse_csv(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(!frames.is_empty(), "capture has no frames");

    let mut per_process: BTreeMap<(String, u32), Vec<_>> = BTreeMap::new();
    for f in &frames {
        per_process
            .entry((f.application.clone(), f.process_id))
            .or_default()
            .push(f);
    }
    for ((app, pid), fs) in per_process {
        let presented: Vec<f64> = fs.iter().filter_map(|f| f.ms_between_presents).collect();
        let displayed: Vec<f64> = fs
            .iter()
            .filter_map(|f| f.ms_between_display_change)
            .collect();
        let with_frame_type = fs.iter().filter(|f| f.frame_type.is_some()).count();
        let modes: std::collections::BTreeSet<_> =
            fs.iter().filter_map(|f| f.present_mode.clone()).collect();
        println!(
            "=== {app} (pid {pid}) rows={} frameTypeRows={with_frame_type} presentModes={modes:?}",
            fs.len()
        );
        println!("presented: {:#?}", compute_metrics(&presented));
        println!("displayed: {:#?}", compute_metrics(&displayed));
    }
}
