//! Platform-independent process tracking: diff successive process snapshots.
//!
//! Identity is (pid, creation time) so a reused PID is seen as a new process (spec ANA-01).

use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessIdentity {
    pub pid: u32,
    /// Executable file name from the process snapshot (always available).
    pub exe_name: String,
    /// Full image path; `None` when the process cannot be opened (e.g. protected/system).
    pub exe_path: Option<String>,
    /// Windows FILETIME creation time; `None` when the process cannot be opened.
    pub created_at: Option<u64>,
}

impl ProcessIdentity {
    fn key(&self) -> (u32, Option<u64>) {
        (self.pid, self.created_at)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "process", rename_all = "camelCase")]
pub enum ProcessEvent {
    Started(ProcessIdentity),
    Exited(ProcessIdentity),
}

pub struct ProcessTracker<M: Fn(&ProcessIdentity) -> bool> {
    matcher: M,
    known: HashMap<(u32, Option<u64>), ProcessIdentity>,
}

impl<M: Fn(&ProcessIdentity) -> bool> ProcessTracker<M> {
    pub fn new(matcher: M) -> Self {
        Self {
            matcher,
            known: HashMap::new(),
        }
    }

    /// Feeds a full snapshot; returns events for matching processes since the previous one.
    pub fn update(&mut self, snapshot: &[ProcessIdentity]) -> Vec<ProcessEvent> {
        let current: HashMap<_, _> = snapshot
            .iter()
            .filter(|p| (self.matcher)(p))
            .map(|p| (p.key(), p.clone()))
            .collect();
        let mut events: Vec<ProcessEvent> = self
            .known
            .iter()
            .filter(|(k, _)| !current.contains_key(k))
            .map(|(_, p)| ProcessEvent::Exited(p.clone()))
            .collect();
        events.extend(
            current
                .iter()
                .filter(|(k, _)| !self.known.contains_key(k))
                .map(|(_, p)| ProcessEvent::Started(p.clone())),
        );
        self.known = current;
        events
    }

    pub fn running(&self) -> impl Iterator<Item = &ProcessIdentity> {
        self.known.values()
    }
}

/// Case-insensitive check that `path` is inside `dir` (component-wise, Windows semantics).
pub fn path_is_under(path: &str, dir: &Path) -> bool {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let path = norm(path);
    let dir = norm(&dir.to_string_lossy());
    !dir.is_empty()
        && path.len() > dir.len()
        && path.starts_with(&dir)
        && path.as_bytes()[dir.len()] == b'\\'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, created: u64, path: &str) -> ProcessIdentity {
        ProcessIdentity {
            pid,
            exe_name: path.rsplit('\\').next().unwrap().into(),
            exe_path: Some(path.into()),
            created_at: Some(created),
        }
    }

    fn under_games(p: &ProcessIdentity) -> bool {
        p.exe_path
            .as_deref()
            .is_some_and(|x| path_is_under(x, Path::new(r"C:\Games\Fixture")))
    }

    #[test]
    fn detects_start_and_exit_of_matching_processes_only() {
        let mut t = ProcessTracker::new(under_games);
        let game = proc(10, 1, r"C:\Games\Fixture\bin\game.exe");
        let other = proc(11, 1, r"C:\Windows\notepad.exe");
        assert_eq!(
            t.update(&[game.clone(), other.clone()]),
            vec![ProcessEvent::Started(game.clone())]
        );
        assert!(t.update(&[game.clone(), other.clone()]).is_empty());
        assert_eq!(t.update(&[other]), vec![ProcessEvent::Exited(game)]);
    }

    #[test]
    fn pid_reuse_is_a_new_process() {
        let mut t = ProcessTracker::new(under_games);
        let first = proc(10, 1, r"C:\Games\Fixture\game.exe");
        let reused = proc(10, 2, r"C:\Games\Fixture\game.exe");
        t.update(std::slice::from_ref(&first));
        let events = t.update(std::slice::from_ref(&reused));
        assert_eq!(events.len(), 2);
        assert!(events.contains(&ProcessEvent::Exited(first)));
        assert!(events.contains(&ProcessEvent::Started(reused)));
    }

    #[test]
    fn launcher_exit_does_not_end_game_process() {
        // Launcher and game both live under the install dir; launcher exits first.
        let mut t = ProcessTracker::new(under_games);
        let launcher = proc(20, 1, r"C:\Games\Fixture\launcher.exe");
        let game = proc(21, 2, r"C:\Games\Fixture\game.exe");
        t.update(&[launcher.clone(), game.clone()]);
        assert_eq!(
            t.update(std::slice::from_ref(&game)),
            vec![ProcessEvent::Exited(launcher)]
        );
        assert_eq!(t.running().count(), 1);
    }

    #[test]
    fn path_matching_is_component_wise_and_case_insensitive() {
        let dir = Path::new(r"C:\Games\Fixture");
        assert!(path_is_under(r"c:\games\fixture\Game.exe", dir));
        assert!(path_is_under("C:/Games/Fixture/sub/x.exe", dir));
        assert!(!path_is_under(r"C:\Games\Fixture2\game.exe", dir));
        assert!(!path_is_under(r"C:\Games\Fixture", dir));
        assert!(!path_is_under(r"C:\x.exe", Path::new("")));
    }
}
