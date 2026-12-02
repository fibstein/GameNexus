# Phase 0 — Technical PoC report

Spec: `docs/Game_Control_Center_Project_Spec.md` (Rev 2.1). Date: 2026-12-02.

Status legend: **PASS** (ran and met the criterion), **FAIL**, **PARTIAL** (ran in a limited
environment; the real-hardware criterion is still open), **NOT TESTED** (with a reproducible
procedure below).

## Test environments actually used

| ID | Environment | Notes |
|---|---|---|
| L | Linux container, Ubuntu 24.04, Rust 1.97, Node 22 | Pure logic, Linux Ludusavi, `cargo check` for `x86_64-pc-windows-gnu` |
| CI-L | GitHub Actions `ubuntu-24.04` | run 46899208074 |
| CI-W | GitHub Actions `windows-2025` (Windows Server 2025 Datacenter 24H2, build 26100.33828, Hyper-V VM, 4 vCPU, 16 GB, no GPU) | run 46899208074. **The runner process is elevated** (`net session` succeeded), so unelevated behaviour is NOT covered by CI. |
| U | Developer's Windows 11 machine | Not yet used — procedures M1–M6 |

## Results per integration

| # | Integration | Status | Evidence | Open item |
|---|---|---|---|---|
| 1 | Tauri 2 skeleton, typed IPC, core-only capability, CSP | PARTIAL | Frontend + Rust build on L, CI-L, CI-W (`cargo build --release` on Windows) | App window launch, cold start and idle RAM: M5 |
| 2 | Steam scan (`libraryfolders.vdf`, `appmanifest_*.acf`) | PARTIAL | Fixture tests PASS (L, CI-L, CI-W): parsing, escapes, malformed manifest as warning, missing library as warning, idempotent rescan | Real Steam install: M1 |
| 3 | Controlled process tracking (Toolhelp snapshot, PID + creation time + path) | PASS (elevated) / NOT TESTED (unelevated) | CI-W: PING.EXE detected 9 ms after spawn, exit detected 36 ms after real exit at 500 ms polling; 133/136 processes resolved path | Unelevated + anti-cheat-protected game: M2 |
| 4 | SQLite (migrations via `user_version`, FK on, WAL, session write/read) | PASS | Unit tests on L, CI-L, CI-W (in-memory and file DB, WAL confirmed) | App command path (`run_controlled_session` → DB) runs only in the app: M5 |
| 5 | Ludusavi 0.31.0 fixture round-trip | PASS | L (real binary), CI-L, CI-W: preview writes nothing; backup → modify/delete → restore → SHA-256 of all original files equal; Turkish characters in file names OK | Locked files, disk full, registry saves: Phase 4 |
| 6 | PresentMon 2.3.1 capture | NOT TESTED | Header-driven CSV parser PASS on a **hand-written** fixture; binary downloaded and hash-pinned on CI-W | Real capture, metric semantics, privilege matrix: M3 |
| 7 | Hardware inventory (registry, GlobalMemoryStatusEx, GetLogicalProcessorInformation, DXGI) + PDH utilization | PARTIAL | CI-W returned CPU, cores, RAM, OS build, 2 DXGI adapters with driver version; PDH CPU and GPU-3D values; no errors | Real GPU, unelevated, NVML temperature feasibility: M4 |
| 8 | Monitor enumeration (QueryDisplayConfig, GetMonitorInfoW, GetDpiForMonitor) | PARTIAL | CI-W: 1 virtual monitor, device path, friendly name, bounds, work area, 96 DPI, 64 Hz | Multi-monitor, mixed DPI, negative coordinates, hotplug: M6 |
| 9 | Default-deny policy guard with fake adapters | PASS | 6 unit tests: defaults, kill switch, MONITOR_ONLY/DISABLED, per-action grant, separate global permissions, revocation → 0 native calls where denied | — |
| 10 | Benchmark Lab feasibility (metrics + stability) | PASS (synthetic only) | 9 unit tests: known-data metrics, invalid samples excluded, target validation, stable/unstable/short/unknown-provenance/capped traces | Real capture: M3 |
| 11 | Power plan / window movement | NOT TESTED by design | Spec Rev 2.1: no real system mutation in Phase 0 | Phase 8/9 with approval |

## Findings that change the design

1. **Ludusavi restore does not remove files that were not in the backup.** The round-trip test
   asserts this. GCC's restore flow (Phase 4) must show such files in the preview and keep them in
   the safety snapshot; a restore is not a mirror.
2. **Ludusavi config isolation works**: `--config <dir>` + `manifest.enable: false` +
   `--no-manifest-update` give deterministic offline runs without touching the user's own Ludusavi
   settings. Real use will need the manifest (network on first run).
3. **PresentMon `FrameType` only exists with the beta `--track_frame_type` flag and requires
   application/driver instrumentation.** Frame-generation provenance will normally be Unknown;
   the stability engine already refuses a Stable verdict in that case.
4. **PresentMon console output is CSV only.** Parser resolves columns by header; missing required
   columns fail loudly.
5. **CI cannot validate privilege behaviour** (runner is elevated) **or GPU/frame metrics** (no GPU,
   Basic Render Driver only).
6. **DXGI returns the Microsoft Basic Render Driver twice** on the VM (one flagged software). UI
   must hide or label software adapters; do not dedupe by name.
7. Registry `ProductName` is not reliable for Windows 10 vs 11; build number (>= 22000) is used.
8. PDH English counter names (`PdhAddEnglishCounterW`) are used so Turkish-localized Windows works;
   not yet verified on a Turkish Windows install (M4).
9. `GetDpiForMonitor` returns 96 for non-DPI-aware processes (the test binary). The app (WebView2
   host) must be per-monitor-DPI-aware; verify in M6.

## Dependency versions (pinned)

| Component | Version | Source / verification |
|---|---|---|
| Tauri / tauri-build / @tauri-apps/cli | 2.13.0 / 2.8.0 / 2.13.0 | crates.io / npm, `Cargo.lock`, `pnpm-lock.yaml` |
| windows-rs | 0.61.3 | Latest is newer; 0.61 kept because its API is verified here (ADR-001) |
| rusqlite | 0.43.0 (`bundled` SQLite) | crates.io |
| React / Vite / TypeScript | 19 / 8.4 / 6.0 | npm |
| Ludusavi | 0.31.0 (released 2026-04-04) | SHA-256 win64 zip `f47a8ad8…8706`, linux tar.gz `7322ff45…068d` (trust on first use; no upstream checksum) |
| PresentMon console | 2.3.1 | SHA-256 `364e5d98…d30c`. v2.6.1 exists (tag seen); asset name could not be listed from this environment. CSV column list in the v2.6.1 README is identical. Upgrade in Monitoring phase. |

## License findings

| Component | License | Notes |
|---|---|---|
| Tauri | MIT / Apache-2.0 | |
| windows-rs | MIT / Apache-2.0 | |
| rusqlite / SQLite | MIT / public domain | |
| Ludusavi | MIT | Redistribution as sidecar allowed with license notice |
| Ludusavi manifest (PCGamingWiki-derived data) | Not reviewed yet | Must be reviewed before release (Phase 12) |
| PresentMon | MIT (Intel) | Redistribution allowed with license notice |
| LibreHardwareMonitor | MPL-2.0 | Not used (Rev 2.1). MPL file-level copyleft would apply if bundled |
| WebView2 Runtime | Microsoft distribution terms | Evergreen bootstrapper via installer; review in Phase 12 |

## Manual validation procedures (developer machine)

Prerequisites (PowerShell, repository root, normal **non-admin** terminal unless stated):

```powershell
pnpm install
.\scripts\fetch-tools.ps1
```

**M1 – Real Steam scan.** `pnpm tauri dev`, press *Steam library scan*. Expected: all installed
games listed with correct install dirs; no duplicates on a second press; warnings for unreadable
libraries only. Report count and any wrong entries.

**M2 – Unelevated process identity.** In a non-admin terminal:
`cd src-tauri; cargo test --test windows_adapters -- --nocapture --test-threads=1`. The output
must say `unelevated: true`. Then start a Steam game (ideally one with anti-cheat), run the test
again and check whether the game's process has `exePath` and `createdAt` in the snapshot (add a
temporary print or use *Controlled session* as reference). Report: resolved / not resolved.

**M3 – PresentMon capture and privilege matrix.** Start a game in windowed/borderless mode, then:

```powershell
.\.tools\PresentMon-2.3.1-x64.exe --process_name <Game>.exe --output_file $env:TEMP\gcc-pm.csv --timed 30 --terminate_after_timed --no_console_stats
```

1. Run it in a **non-admin** terminal: record whether it captures or reports an access error.
2. Run it in an **admin** terminal: should capture.
3. Optional, real system change, only if you approve: add your user to *Performance Log Users*
   (`Add-LocalGroupMember -SID S-1-5-32-559 -Member $env:USERNAME`, admin terminal, then sign out/in)
   and repeat step 1. Remove later with `Remove-LocalGroupMember -SID S-1-5-32-559 -Member $env:USERNAME`.
4. Parse the capture: `cd src-tauri; $env:PRESENTMON_CSV="$env:TEMP\gcc-pm.csv"; cargo test --test presentmon_capture -- --ignored --nocapture`
5. Compare average FPS with an independent tool (e.g. in-game counter or PresentMon's own console
   stats) for the same 30 s. Share the CSV header line and the printed metrics.

**M4 – Hardware inventory on real hardware.** In the app press *Hardware inventory* and
*Utilization sample* while idle and while a game runs. Compare GPU name, VRAM, driver version and
utilization with Task Manager. Optional GPU temperature feasibility (NVIDIA only):
`nvidia-smi --query-gpu=temperature.gpu,driver_version --format=csv`.

**M5 – Cold start and idle resources.** Build: `pnpm tauri build` (installer not needed, use
`src-tauri\target\release\game-control-center.exe`). Measure time to window visible (3 runs) and,
after 60 s idle, the total working set of the process tree (app + `msedgewebview2.exe` children)
from Task Manager *Details* or `Get-Process`. Report the numbers; the spec target (< 150 MB) is
provisional.

**M6 – Monitors.** Press *Monitors* with your normal setup; if possible with two monitors at
different scaling and one positioned left of the primary (negative X). Unplug one, press again.
Expected: correct bounds/DPI/refresh, no errors, no display change.

## Unresolved risks

- PresentMon privilege path (group membership vs on-demand elevation): depends on M3.
- Anti-cheat behaviour of `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` on protected games: M2.
- WebView2 idle memory vs target: M5.
- Ludusavi manifest licensing and network dependency on first run.
- Steam `StateFlags` semantics are community-documented, not official.
- Processor groups (> 64 logical CPUs) not covered by core counting.
