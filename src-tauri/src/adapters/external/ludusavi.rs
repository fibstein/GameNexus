//! Ludusavi CLI adapter (SAV-01). Uses the documented `--api` JSON output; arguments verified
//! against docs/cli.md for v0.31.0. GCC always passes its own `--config` directory so it never
//! reads or modifies the user's personal Ludusavi configuration.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PINNED_VERSION: &str = "0.31.0";

#[derive(Debug, thiserror::Error)]
pub enum LudusaviError {
    #[error("failed to start ludusavi: {0}")]
    Spawn(std::io::Error),
    #[error("ludusavi exited with {code:?}: {stderr}")]
    Failed { code: Option<i32>, stderr: String },
    #[error("unexpected ludusavi output: {0}")]
    Output(serde_json::Error),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiOutput {
    pub overall: Overall,
    #[serde(default)]
    pub games: BTreeMap<String, GameResult>,
    /// Present when Ludusavi reports problems (e.g. some games failed); kept raw.
    pub errors: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overall {
    pub total_games: u64,
    pub total_bytes: u64,
    pub processed_games: u64,
    pub processed_bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameResult {
    pub decision: String,
    pub change: String,
    #[serde(default)]
    pub files: BTreeMap<String, FileResult>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileResult {
    pub change: String,
    pub bytes: u64,
    #[serde(default)]
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Backup,
    Restore,
}

pub struct Ludusavi {
    pub binary: PathBuf,
    pub config_dir: PathBuf,
    pub allow_manifest_update: bool,
}

impl Ludusavi {
    pub fn args(&self, op: Operation, backup_dir: &Path, game: &str, preview: bool) -> Vec<String> {
        let mut args = vec![
            "--config".into(),
            self.config_dir.to_string_lossy().into_owned(),
        ];
        if !self.allow_manifest_update {
            args.push("--no-manifest-update".into());
        }
        args.push(match op {
            Operation::Backup => "backup".into(),
            Operation::Restore => "restore".into(),
        });
        args.extend(["--api".into(), "--force".into(), "--no-cloud-sync".into()]);
        if preview {
            args.push("--preview".into());
        }
        args.extend(["--path".into(), backup_dir.to_string_lossy().into_owned()]);
        // Game names are passed as a single argument (no shell), after options.
        args.push(game.into());
        args
    }

    pub fn run(
        &self,
        op: Operation,
        backup_dir: &Path,
        game: &str,
        preview: bool,
    ) -> Result<ApiOutput, LudusaviError> {
        let output = Command::new(&self.binary)
            .args(self.args(op, backup_dir, game, preview))
            .output()
            .map_err(LudusaviError::Spawn)?;
        if !output.status.success() {
            return Err(LudusaviError::Failed {
                code: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr)
                    .chars()
                    .take(2000)
                    .collect(),
            });
        }
        parse_api_output(&output.stdout)
    }
}

pub fn parse_api_output(stdout: &[u8]) -> Result<ApiOutput, LudusaviError> {
    serde_json::from_slice(stdout).map_err(LudusaviError::Output)
}

/// Writes a GCC-owned Ludusavi config with a single custom game whose save files are `files`.
/// Manifest and release checks are disabled for deterministic fixture runs.
pub fn write_fixture_config(
    config_dir: &Path,
    game: &str,
    files: &[PathBuf],
) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir)?;
    let mut yaml = String::from(
        "manifest:\n  enable: false\nrelease:\n  check: false\nroots: []\ncustomGames:\n",
    );
    yaml.push_str(&format!("  - name: {}\n    files:\n", yaml_string(game)));
    for f in files {
        yaml.push_str(&format!(
            "      - {}\n",
            yaml_string(&f.to_string_lossy().replace('\\', "/"))
        ));
    }
    std::fs::write(config_dir.join("config.yaml"), yaml)
}

fn yaml_string(s: &str) -> String {
    serde_json::to_string(s).expect("string serialization cannot fail") // JSON strings are valid YAML
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_documented_arguments() {
        let l = Ludusavi {
            binary: "ludusavi".into(),
            config_dir: "cfg".into(),
            allow_manifest_update: false,
        };
        assert_eq!(
            l.args(Operation::Restore, Path::new("bk"), "Game; rm -rf /", true),
            [
                "--config",
                "cfg",
                "--no-manifest-update",
                "restore",
                "--api",
                "--force",
                "--no-cloud-sync",
                "--preview",
                "--path",
                "bk",
                "Game; rm -rf /"
            ]
        );
    }

    #[test]
    fn parses_recorded_api_output() {
        // Shape recorded from a real ludusavi 0.31.0 run (Linux, fixture game), paths shortened.
        let json = br#"{"overall":{"totalGames":1,"totalBytes":4111,"processedGames":1,"processedBytes":4111,
            "changedGames":{"new":1,"different":0,"same":0}},
            "games":{"GCC Fixture Game":{"decision":"Processed","change":"New",
            "files":{"/tmp/saves/slot1.sav":{"change":"New","bytes":15}},"registry":{}}}}"#;
        let out = parse_api_output(json).unwrap();
        assert_eq!(out.overall.processed_bytes, 4111);
        let game = &out.games["GCC Fixture Game"];
        assert_eq!(game.decision, "Processed");
        assert!(!game.files["/tmp/saves/slot1.sav"].failed);
        assert!(parse_api_output(b"not json").is_err());
    }
}
