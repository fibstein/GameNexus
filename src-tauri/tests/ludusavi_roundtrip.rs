//! Ludusavi fixture round-trip (SAV acceptance). Requires a pinned ludusavi binary:
//!   LUDUSAVI_BIN=/path/to/ludusavi cargo test --test ludusavi_roundtrip -- --ignored
//! Uses only disposable temp directories.

use gcc_lib::adapters::external::ludusavi::{Ludusavi, Operation, write_fixture_config};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const GAME: &str = "GCC Fixture Game";

fn hashes(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let digest = Sha256::digest(std::fs::read(&path).unwrap());
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    format!("{digest:x}"),
                );
            }
        }
    }
    out
}

#[test]
#[ignore = "needs LUDUSAVI_BIN"]
fn backup_mutate_restore_restores_original_hashes() {
    let bin = std::env::var_os("LUDUSAVI_BIN").expect("set LUDUSAVI_BIN");
    let tmp = tempfile::tempdir().unwrap();
    let saves = tmp.path().join("saves");
    std::fs::create_dir_all(saves.join("sub dir")).unwrap();
    std::fs::write(saves.join("slot1.sav"), b"slot1-original").unwrap();
    std::fs::write(
        saves.join("sub dir").join("data.bin"),
        (0..=255u8).cycle().take(65_536).collect::<Vec<_>>(),
    )
    .unwrap();
    std::fs::write(saves.join("unicode-ğüşıöç.sav"), b"turkish name").unwrap();
    let original = hashes(&saves);

    let l = Ludusavi {
        binary: bin.into(),
        config_dir: tmp.path().join("cfg"),
        allow_manifest_update: false,
    };
    write_fixture_config(&l.config_dir, GAME, std::slice::from_ref(&saves)).unwrap();
    let backup_dir = tmp.path().join("backup");

    let preview = l.run(Operation::Backup, &backup_dir, GAME, true).unwrap();
    assert_eq!(preview.games[GAME].files.len(), 3);
    assert!(!backup_dir.exists(), "preview must not write a backup");

    let backup = l.run(Operation::Backup, &backup_dir, GAME, false).unwrap();
    assert_eq!(backup.overall.processed_games, 1);
    assert!(backup.games[GAME].files.values().all(|f| !f.failed));

    std::fs::write(saves.join("slot1.sav"), b"corrupted").unwrap();
    std::fs::remove_file(saves.join("sub dir").join("data.bin")).unwrap();
    std::fs::write(saves.join("extra-after-backup.sav"), b"new").unwrap();

    let restore = l.run(Operation::Restore, &backup_dir, GAME, false).unwrap();
    assert_eq!(restore.overall.processed_games, 1);

    let mut after = hashes(&saves);
    // Contract finding: restore overwrites/creates backed-up files but does not delete files that
    // were not in the backup. GCC's restore flow must account for this (safety snapshot + preview).
    assert!(after.remove(Path::new("extra-after-backup.sav")).is_some());
    assert_eq!(after, original);
}
