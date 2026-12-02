//! PresentMon console adapter (MON-01). The console app writes CSV only (no JSON); columns are
//! resolved by header name so column order changes do not silently shift values.
//! Column names verified against README-ConsoleApplication.md (PresentMon 2.x, default metrics).

use std::collections::HashMap;
use std::path::Path;

/// Version the parser contract targets. A recorded real capture must replace the hand-written
/// fixture before this is considered validated (see docs/TECHNICAL_POC.md).
pub const TARGET_MAJOR_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub application: String,
    pub process_id: u32,
    pub present_mode: Option<String>,
    pub sync_interval: Option<i32>,
    /// `MsBetweenPresents`: interval between this and the previous Present() call.
    pub ms_between_presents: Option<f64>,
    /// `MsBetweenDisplayChange`: displayed-frame interval; `None` for frames not displayed.
    pub ms_between_display_change: Option<f64>,
    pub ms_gpu_busy: Option<f64>,
    /// Only present with `--track_frame_type` (beta, requires app/driver instrumentation).
    pub frame_type: Option<String>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CsvError {
    #[error("empty CSV")]
    Empty,
    #[error("required column missing: {0}")]
    MissingColumn(&'static str),
    #[error("line {line}: {message}")]
    Row { line: usize, message: String },
}

const REQUIRED: [&str; 3] = ["Application", "ProcessID", "MsBetweenPresents"];

pub fn parse_csv(text: &str) -> Result<Vec<Frame>, CsvError> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let (_, header) = lines.next().ok_or(CsvError::Empty)?;
    let columns: HashMap<String, usize> = split_csv_line(header.trim_start_matches('\u{feff}'))
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name, i))
        .collect();
    for name in REQUIRED {
        if !columns.contains_key(name) {
            return Err(CsvError::MissingColumn(name));
        }
    }
    let mut frames = Vec::new();
    for (index, line) in lines {
        let fields = split_csv_line(line);
        let get = |name: &str| {
            columns
                .get(name)
                .and_then(|&i| fields.get(i))
                .map(String::as_str)
        };
        let number = |name: &str| get(name).and_then(parse_number);
        let process_id = get("ProcessID")
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| CsvError::Row {
                line: index + 1,
                message: "invalid ProcessID".into(),
            })?;
        frames.push(Frame {
            application: get("Application").unwrap_or_default().to_owned(),
            process_id,
            present_mode: get("PresentMode").map(str::to_owned),
            sync_interval: get("SyncInterval").and_then(|v| v.parse().ok()),
            ms_between_presents: number("MsBetweenPresents"),
            ms_between_display_change: number("MsBetweenDisplayChange"),
            ms_gpu_busy: number("MsGPUBusy"),
            frame_type: get("FrameType")
                .filter(|v| !v.is_empty() && *v != "NA")
                .map(str::to_owned),
        });
    }
    Ok(frames)
}

/// "NA" and empty values are missing data, never zero.
fn parse_number(v: &str) -> Option<f64> {
    match v.trim() {
        "" | "NA" => None,
        s => s.parse::<f64>().ok().filter(|x| x.is_finite()),
    }
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                current.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => fields.push(std::mem::take(&mut current)),
            (c, _) => current.push(c),
        }
    }
    fields.push(current);
    fields
}

/// Arguments for a bounded capture of one process to a CSV file. Documented options only.
pub fn capture_args(process_id: u32, output_csv: &Path, seconds: u32) -> Vec<String> {
    vec![
        "--process_id".into(),
        process_id.to_string(),
        "--output_file".into(),
        output_csv.to_string_lossy().into_owned(),
        "--timed".into(),
        seconds.clamp(1, 600).to_string(),
        "--terminate_after_timed".into(),
        "--no_console_stats".into(),
        "--session_name".into(),
        "GameControlCenter".into(),
        "--stop_existing_session".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../tests/fixtures/presentmon/handwritten_v2_default.csv"),
        )
        .unwrap()
    }

    #[test]
    fn parses_by_header_and_keeps_na_as_missing() {
        let frames = parse_csv(&fixture()).unwrap();
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0].application, "Fixture Game, Deluxe.exe");
        assert_eq!(frames[0].process_id, 4321);
        assert_eq!(frames[0].ms_between_presents, Some(16.67));
        assert_eq!(
            frames[2].ms_between_display_change, None,
            "NA must not become 0"
        );
        assert_eq!(
            frames[0].frame_type, None,
            "no FrameType column without --track_frame_type"
        );
    }

    #[test]
    fn missing_required_column_is_a_contract_failure() {
        assert_eq!(
            parse_csv("Application,ProcessID\nx.exe,1\n"),
            Err(CsvError::MissingColumn("MsBetweenPresents"))
        );
        assert_eq!(parse_csv(""), Err(CsvError::Empty));
    }

    #[test]
    fn capture_args_are_bounded() {
        let args = capture_args(7, Path::new("out.csv"), 100_000);
        assert_eq!(args[5], "600");
        assert!(args.contains(&"--terminate_after_timed".to_string()));
    }
}
