//! Frame-time metrics and target-FPS stability classification (spec §3.11, "Stability definition").
//!
//! Pure, read-only logic. Thresholds are product policy, not a universal definition.
//!
//! Metric definitions (documented here so results are reproducible):
//! - Valid frame: finite frame time > 0 ms. Anything else is counted as invalid and excluded.
//! - Average FPS: valid frames / total valid time (time-weighted, not mean of per-frame FPS).
//! - 1% low FPS: 1000 / mean of the slowest 1% valid frame times. Requires >= 100 valid frames.
//! - 0.1% low FPS: same with slowest 0.1%. Requires >= 1000 valid frames.
//! - P95/P99 frame time: nearest-rank percentile of valid frame times. Requires >= 100 frames.

use serde::Serialize;

pub const MIN_FRAMES_ONE_PERCENT: usize = 100;
pub const MIN_FRAMES_POINT_ONE_PERCENT: usize = 1000;
pub const MIN_FRAMES_PERCENTILE: usize = 100;
pub const MAX_TARGET_FPS: f64 = 1000.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameMetrics {
    pub total_frames: usize,
    pub valid_frames: usize,
    pub invalid_frames: usize,
    pub valid_duration_ms: f64,
    pub avg_fps: f64,
    pub one_percent_low_fps: Option<f64>,
    pub point_one_percent_low_fps: Option<f64>,
    pub p95_frame_time_ms: Option<f64>,
    pub p99_frame_time_ms: Option<f64>,
}

/// Returns `None` when there is no valid frame at all.
pub fn compute_metrics(frame_times_ms: &[f64]) -> Option<FrameMetrics> {
    let mut valid: Vec<f64> = frame_times_ms
        .iter()
        .copied()
        .filter(|t| t.is_finite() && *t > 0.0)
        .collect();
    if valid.is_empty() {
        return None;
    }
    valid.sort_by(|a, b| a.total_cmp(b));
    let n = valid.len();
    let total: f64 = valid.iter().sum();
    let low = |fraction: f64, min: usize| {
        (n >= min).then(|| {
            let k = ((n as f64) * fraction).floor() as usize;
            let slowest = &valid[n - k..];
            1000.0 / (slowest.iter().sum::<f64>() / k as f64)
        })
    };
    let percentile = |p: f64| {
        (n >= MIN_FRAMES_PERCENTILE).then(|| {
            let rank = ((p / 100.0) * n as f64).ceil() as usize;
            valid[rank.clamp(1, n) - 1]
        })
    };
    Some(FrameMetrics {
        total_frames: frame_times_ms.len(),
        valid_frames: n,
        invalid_frames: frame_times_ms.len() - n,
        valid_duration_ms: total,
        avg_fps: 1000.0 * n as f64 / total,
        one_percent_low_fps: low(0.01, MIN_FRAMES_ONE_PERCENT),
        point_one_percent_low_fps: low(0.001, MIN_FRAMES_POINT_ONE_PERCENT),
        p95_frame_time_ms: percentile(95.0),
        p99_frame_time_ms: percentile(99.0),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "state", content = "fps", rename_all = "camelCase")]
pub enum FpsCap {
    Off,
    Limit(f64),
    Unknown,
}

/// Mandatory run metadata (spec Rev 2.1, R4). `None` means unknown.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunConditions {
    pub fps_cap: FpsCap,
    pub vsync: Option<bool>,
    /// `Some(false)`: the series contains only application-rendered frames.
    pub frame_generation: Option<bool>,
}

/// Default values follow the spec example; they are product policy and configurable.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StabilityCriteria {
    pub min_valid_duration_ms: f64,
    pub one_percent_low_ratio: f64,
    pub within_budget_multiplier: f64,
    pub within_budget_min_fraction: f64,
    pub p99_budget_multiplier: f64,
}

impl Default for StabilityCriteria {
    fn default() -> Self {
        Self {
            min_valid_duration_ms: 60_000.0,
            one_percent_low_ratio: 0.9,
            within_budget_multiplier: 1.1,
            within_budget_min_fraction: 0.95,
            p99_budget_multiplier: 1.25,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Stable,
    Unstable,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: &'static str,
    /// `None` = could not be evaluated (missing data).
    pub passed: Option<bool>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Headroom {
    /// Average FPS above target, in percent.
    Measured {
        percent_over_target: f64,
    },
    Unknown {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    pub target_fps: f64,
    pub frame_budget_ms: f64,
    pub metrics: Option<FrameMetrics>,
    pub verdict: Verdict,
    pub checks: Vec<Check>,
    pub headroom: Headroom,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TargetError {
    #[error("target FPS must be a finite number in (0, {MAX_TARGET_FPS}]")]
    Invalid,
}

pub fn frame_budget_ms(target_fps: f64) -> Result<f64, TargetError> {
    if target_fps.is_finite() && target_fps > 0.0 && target_fps <= MAX_TARGET_FPS {
        Ok(1000.0 / target_fps)
    } else {
        Err(TargetError::Invalid)
    }
}

pub fn evaluate(
    frame_times_ms: &[f64],
    target_fps: f64,
    conditions: &RunConditions,
    criteria: &StabilityCriteria,
) -> Result<Evaluation, TargetError> {
    let budget = frame_budget_ms(target_fps)?;
    let metrics = compute_metrics(frame_times_ms);
    let mut notes =
        vec!["Thermal throttling not evaluated (no supported telemetry in this run).".to_owned()];
    let headroom = headroom(metrics.as_ref(), target_fps, conditions);

    let Some(m) = metrics.clone() else {
        return Ok(Evaluation {
            target_fps,
            frame_budget_ms: budget,
            metrics: None,
            verdict: Verdict::Unknown,
            checks: vec![],
            headroom,
            notes: vec!["No valid frames.".into()],
        });
    };

    let within_limit = budget * criteria.within_budget_multiplier;
    let within = frame_times_ms
        .iter()
        .filter(|t| t.is_finite() && **t > 0.0 && **t <= within_limit)
        .count();
    let within_fraction = within as f64 / m.valid_frames as f64;

    let checks = vec![
        Check {
            name: "avgFps",
            passed: Some(m.avg_fps >= target_fps),
            detail: format!("avg {:.1} FPS vs target {target_fps}", m.avg_fps),
        },
        Check {
            name: "onePercentLow",
            passed: m
                .one_percent_low_fps
                .map(|v| v >= criteria.one_percent_low_ratio * target_fps),
            detail: format!(
                "1% low {} vs >= {:.1}",
                fmt_opt(m.one_percent_low_fps),
                criteria.one_percent_low_ratio * target_fps
            ),
        },
        Check {
            name: "framesWithinBudget",
            passed: Some(within_fraction >= criteria.within_budget_min_fraction),
            detail: format!(
                "{:.1}% of frames <= {within_limit:.2} ms (required {:.0}%)",
                within_fraction * 100.0,
                criteria.within_budget_min_fraction * 100.0
            ),
        },
        Check {
            name: "p99FrameTime",
            passed: m
                .p99_frame_time_ms
                .map(|v| v <= budget * criteria.p99_budget_multiplier),
            detail: format!(
                "P99 {} ms vs <= {:.2} ms",
                fmt_opt(m.p99_frame_time_ms),
                budget * criteria.p99_budget_multiplier
            ),
        },
    ];

    let verdict = if conditions.frame_generation != Some(false) {
        notes.push(
            "Frame provenance unknown or includes generated frames: metrics describe presented frames and cannot satisfy a rendered-FPS target."
                .into(),
        );
        Verdict::Unknown
    } else if m.valid_duration_ms < criteria.min_valid_duration_ms {
        notes.push(format!(
            "Insufficient sample: {:.1} s valid, policy requires {:.0} s.",
            m.valid_duration_ms / 1000.0,
            criteria.min_valid_duration_ms / 1000.0
        ));
        Verdict::Unknown
    } else if checks.iter().any(|c| c.passed == Some(false)) {
        Verdict::Unstable
    } else if checks.iter().any(|c| c.passed.is_none()) {
        Verdict::Unknown
    } else {
        Verdict::Stable
    };

    Ok(Evaluation {
        target_fps,
        frame_budget_ms: budget,
        metrics,
        verdict,
        checks,
        headroom,
        notes,
    })
}

fn headroom(metrics: Option<&FrameMetrics>, target_fps: f64, c: &RunConditions) -> Headroom {
    let unknown = |reason: &str| Headroom::Unknown {
        reason: reason.into(),
    };
    match (metrics, c.fps_cap, c.vsync) {
        (None, ..) => unknown("no valid frames"),
        (_, FpsCap::Unknown, _) => unknown("FPS cap state unknown"),
        (_, FpsCap::Limit(cap), _) if cap <= target_fps * 1.05 => {
            unknown("FPS cap at or near target hides headroom")
        }
        (_, _, None) => unknown("VSync state unknown"),
        (_, _, Some(true)) => unknown("VSync may cap FPS at refresh rate"),
        (Some(m), _, Some(false)) => Headroom::Measured {
            percent_over_target: (m.avg_fps / target_fps - 1.0) * 100.0,
        },
    }
}

fn fmt_opt(v: Option<f64>) -> String {
    v.map_or_else(|| "unknown".into(), |v| format!("{v:.2}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RENDERED_UNCAPPED: RunConditions = RunConditions {
        fps_cap: FpsCap::Off,
        vsync: Some(false),
        frame_generation: Some(false),
    };

    /// Deterministic synthetic trace: `seconds` of frames at `base_ms`, with a `spike_ms` frame
    /// every `spike_every` frames (0 = none).
    fn trace(seconds: f64, base_ms: f64, spike_ms: f64, spike_every: usize) -> Vec<f64> {
        let mut out = Vec::new();
        let mut elapsed = 0.0;
        let mut i = 0;
        while elapsed < seconds * 1000.0 {
            i += 1;
            let t = if spike_every > 0 && i % spike_every == 0 {
                spike_ms
            } else {
                base_ms
            };
            out.push(t);
            elapsed += t;
        }
        out
    }

    #[test]
    fn metrics_on_known_data() {
        // 99 frames at 10 ms + 1 frame at 50 ms.
        let mut frames = vec![10.0; 99];
        frames.push(50.0);
        let m = compute_metrics(&frames).unwrap();
        assert_eq!(m.valid_frames, 100);
        assert!((m.avg_fps - 1000.0 * 100.0 / 1040.0).abs() < 1e-9);
        assert_eq!(m.one_percent_low_fps, Some(20.0)); // slowest 1 frame = 50 ms
        assert_eq!(m.point_one_percent_low_fps, None); // < 1000 frames
        assert_eq!(m.p99_frame_time_ms, Some(10.0)); // rank 99 of 100
        assert_eq!(m.p95_frame_time_ms, Some(10.0));
    }

    #[test]
    fn invalid_samples_are_excluded_not_zeroed() {
        let m = compute_metrics(&[10.0, f64::NAN, -1.0, 0.0, f64::INFINITY, 10.0]).unwrap();
        assert_eq!((m.valid_frames, m.invalid_frames), (2, 4));
        assert_eq!(m.avg_fps, 100.0);
        assert_eq!(m.one_percent_low_fps, None);
        assert!(compute_metrics(&[f64::NAN]).is_none());
    }

    #[test]
    fn target_validation_and_frame_budget() {
        assert_eq!(frame_budget_ms(60.0), Ok(1000.0 / 60.0));
        assert_eq!(frame_budget_ms(144.0), Ok(1000.0 / 144.0));
        for bad in [0.0, -30.0, f64::NAN, f64::INFINITY, 5000.0] {
            assert_eq!(frame_budget_ms(bad), Err(TargetError::Invalid));
        }
    }

    #[test]
    fn steady_trace_is_stable_with_measured_headroom() {
        let e = evaluate(
            &trace(70.0, 7.0, 0.0, 0),
            120.0,
            &RENDERED_UNCAPPED,
            &StabilityCriteria::default(),
        )
        .unwrap();
        assert_eq!(e.verdict, Verdict::Stable, "{:?}", e.checks);
        assert!(
            matches!(e.headroom, Headroom::Measured { percent_over_target } if percent_over_target > 18.0)
        );
    }

    #[test]
    fn stuttering_trace_is_unstable() {
        // Average is above 60 FPS, but every 20th frame is a 60 ms hitch.
        let frames = trace(70.0, 12.0, 60.0, 20);
        let e = evaluate(
            &frames,
            60.0,
            &RENDERED_UNCAPPED,
            &StabilityCriteria::default(),
        )
        .unwrap();
        assert!(e.metrics.as_ref().unwrap().avg_fps >= 60.0);
        assert_eq!(e.verdict, Verdict::Unstable);
        assert_eq!(
            e.checks
                .iter()
                .find(|c| c.name == "onePercentLow")
                .unwrap()
                .passed,
            Some(false)
        );
    }

    #[test]
    fn same_trace_changes_verdict_with_custom_target() {
        let frames = trace(70.0, 12.0, 0.0, 0); // ~83 FPS
        let c = StabilityCriteria::default();
        assert_eq!(
            evaluate(&frames, 60.0, &RENDERED_UNCAPPED, &c)
                .unwrap()
                .verdict,
            Verdict::Stable
        );
        assert_eq!(
            evaluate(&frames, 90.0, &RENDERED_UNCAPPED, &c)
                .unwrap()
                .verdict,
            Verdict::Unstable
        );
    }

    #[test]
    fn short_run_is_unknown() {
        let e = evaluate(
            &trace(10.0, 7.0, 0.0, 0),
            60.0,
            &RENDERED_UNCAPPED,
            &StabilityCriteria::default(),
        )
        .unwrap();
        assert_eq!(e.verdict, Verdict::Unknown);
    }

    #[test]
    fn unknown_frame_provenance_cannot_be_stable() {
        for fg in [None, Some(true)] {
            let cond = RunConditions {
                frame_generation: fg,
                ..RENDERED_UNCAPPED
            };
            let e = evaluate(
                &trace(70.0, 7.0, 0.0, 0),
                60.0,
                &cond,
                &StabilityCriteria::default(),
            )
            .unwrap();
            assert_eq!(e.verdict, Verdict::Unknown, "{fg:?}");
        }
    }

    #[test]
    fn capped_or_vsync_runs_report_unknown_headroom() {
        let frames = trace(70.0, 1000.0 / 60.0, 0.0, 0);
        for cond in [
            RunConditions {
                fps_cap: FpsCap::Limit(60.0),
                ..RENDERED_UNCAPPED
            },
            RunConditions {
                fps_cap: FpsCap::Unknown,
                ..RENDERED_UNCAPPED
            },
            RunConditions {
                vsync: Some(true),
                ..RENDERED_UNCAPPED
            },
            RunConditions {
                vsync: None,
                ..RENDERED_UNCAPPED
            },
        ] {
            let e = evaluate(&frames, 60.0, &cond, &StabilityCriteria::default()).unwrap();
            assert!(matches!(e.headroom, Headroom::Unknown { .. }), "{cond:?}");
        }
    }
}
