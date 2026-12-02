# Game Control Center (GCC) — Standalone Product & Engineering Specification

**Revision:** 2.1 | **Target:** Windows desktop | **Status:** Proposed, Phase 0 in progress

This document is the authoritative handoff for a coding agent with no prior conversation context. It supersedes earlier designs where performance optimization could run by default. Implement incrementally; do not build all modules in one pass.

### Revision 2.1 changes (summary)

| ID | Section | Change | Reason |
|---|---|---|---|
| R1 | 3.6, 5, 6 | LibreHardwareMonitor and the .NET helper removed from P0. Default sensors use driverless, unelevated sources (PDH counters, DXGI, NVML/ADLX when present). CPU temperature is optional/unavailable by default. LHM is a P2 opt-in with explicit kernel-driver warning. | LHM loads a ring-0 driver: conflicts with the no-kernel-driver intent, anti-cheat risk, requires admin. |
| R2 | 4, 5, 3.6 | Explicit privilege model: main app always runs unelevated. PresentMon access via Performance Log Users membership or on-demand elevated PresentMon process; chosen in Phase 0. | Elevated main app would launch games elevated and prompt UAC on every start. |
| R3 | 1, 3.11 | Advisor reframed: first releases are a local **Benchmark Lab** (measure, classify, rank user-tested configurations). Pre-play recommendations only with real evidence; requirements data is a hint, never FPS. | No structured official requirements source and no licensed free benchmark dataset. |
| R4 | 3.11 | FPS cap/VSync/frame-generation state is mandatory run metadata; capped runs report headroom as Unknown. | Capped average FPS clamps at target and hides headroom. |
| R5 | 8 | Roadmap reordered: Monitoring and Advisor before Boost; Boost moved after Displays. | Boost is highest risk / lowest proven value and needs Monitoring to measure any effect. |
| R6 | 3.5, 8 | Mod Manager scoped to one game-specific adapter; generic ZIP deploy is a backend primitive, not a universal promise. | Mod ecosystems differ per game; mature dedicated tools exist. |
| R7 | 3.4 | Process detection uses adaptive polling (no WMI start traces). | WMI process start traces require admin. |
| R8 | 4, 6 | Operation journal / mutation lease introduced only with the first module that mutates (Saves restore, then Boost). Advisor providers start as a pure evaluate function + telemetry source. | Avoid premature abstraction. |
| R9 | 5 | PresentMon console output is CSV; consumed via version-pinned column contract tests. | PresentMon console has no JSON output. |
| R10 | 7 | Idle RAM target is provisional until measured; WebView2 alone may consume most of 150 MB. | Unvalidated target. |
| R11 | 6, 10 | Repository root is the project root; spec lives in `docs/`; agent rules in `CLAUDE.md`. | Matches actual repo and agent tooling. |
| R12 | 3.2 | Ludusavi restore is not atomic; GCC owns safety snapshot and hash verification. Registry rollback relies on the Ludusavi safety backup, no custom registry journal. | Avoid duplicating backend behaviour. |

## 1. Product vision and scope

Build a local-first personal Windows game management application that combines game discovery and launching, save protection, optional automation, session analytics, mods, telemetry, file/storage management, notes, update tracking, monitor profiles and a local benchmark lab that evaluates user-tested graphics configurations against a target FPS (evidence-based recommendations only). Runtime AI, mandatory accounts, cloud backend, subscriptions, kernel-driver development, DLL injection and anti-cheat bypass are out of scope. Internet is optional for metadata and external benchmark providers. Windows 11 x64 is the primary validation target; Windows 10 x64 compatibility is best-effort and must be tested separately. Turkish and English UI; dark/light/system themes. System tray, optional startup with Windows, explicit full exit. On exit warn about active monitoring or pending recovery; never pretend tracking continues after process exit.

### Non-negotiable consent model

Performance changes are opt-in, globally and per game. Default `MONITOR_ONLY`: read-only telemetry and recommendations; no changes to power plans, process priority, affinity, applications, game config, GPU settings, display modes or FPS limit. `DISABLED` turns off performance tracking/advice for the game; other modules remain independent. `CUSTOM_OPTIMIZATION` requires explicit per-action permission. Global `neverModifySystemSettings` defaults true and overrides all system/display/game-settings mutations; user must explicitly turn it off before enabling any such action. Separate explicit permission for application closing and graphics configuration edits; no blanket permission or implicit consent from selecting a target FPS. Save backups, manually requested restore and mod management have their own independent consent workflows. Display window placement is also opt-in, default off. No changes when a game is merely selected, scanned, detected or benchmarked. No silent application of advice. Monitoring can be disabled globally or per game; when disabled, stop collectors. Always restore reversible temporary system changes when session ends, including failure/restart recovery; never promise recovery of unsaved app content. Permission revocation blocks new mutations and safely restores outstanding changes. Existing user changes must not be overwritten silently by rollback.

## 2. UX and screens

Navigation: Dashboard, Library, Game Detail, Saves, Boost, Performance, Performance Advisor, Mods, Analytics, Storage, Notes, Updates, Displays, Settings, Activity Log. Dashboard shows active sessions, recent games, save health, disk status and optional telemetry. Game Detail tabs consolidate all modules for a particular installation; Play launches via platform, with an explicit preview of enabled actions. Show permissions, unsupported capabilities and data provenance. All long jobs have progress, cancellation where safe, errors and retry. Never use fake production metrics; fixtures clearly labelled. Keyboard accessibility, responsive desktop layout, DPI awareness, localization and accessible status indicators.

## 3. Functional requirements (P0 essential for a module; P1 extension; P2 later)

### 3.1 Unified Game Library (LIB)
- LIB-01 P0: discover installed Steam games using local manifests; manual EXE/shortcut import. Stable IDs and idempotent rescans; preserve user edits. Installation status and executable matching rules.
- LIB-02 P0: launch using platform URI or validated executable/arguments; never bypass DRM. Detect externally launched games. Handle launcher/anti-cheat bootstrapper vs actual game process.
- LIB-03 P0: search, sort, filter by platform/install status; game details, size, metadata and cached artwork with permitted sources, fallback placeholders.
- LIB-04 P1: independent adapters for Epic, GOG, Xbox/Game Pass, EA App, Ubisoft Connect, Battle.net; each advertises capabilities. Restricted installations may expose limited paths/actions; no permission bypass.
- LIB-05 P1: favorites, collections, tags, Playing/Completed/Backlog/Dropped, user-approved cross-platform grouping while preserving installation IDs; optional owned-but-uninstalled imports only via supported account integrations. Install/uninstall delegated to platform where possible.
- Acceptance: repeat scan creates no duplicates; Steam and standalone launches work on Windows; inaccessible platform degrades gracefully; manual entries survive rescan.

### 3.2 Save Manager (SAV)
- SAV-01 P0: integrate Ludusavi CLI behind adapter; auto-detect supported save paths, manual path override, registry support only when verified. Preview detected files and exclusions.
- SAV-02 P0: manual backup, optional pre-launch and post-exit backups, version history with timestamps, size, reason, verification status; post-exit wait for file stability with timeout; report unresolved cloud sync rather than assume completion.
- SAV-03 P0: restore preview and explicit confirmation; require game closed; verify chosen backup, create verified safety snapshot of current saves (including registry entries via Ludusavi), journal the restore operation, verify file hashes after restore and restore the safety snapshot on failure. Ludusavi restore is not atomic, so GCC owns snapshot and verification; no custom registry journal. Never delete last good backup.
- SAV-04 P1: retention count/age, pinned backups, compression/dedup supported by backend, unchanged backup skipping, external disk/NAS/selected sync folder, portable export. Retention only after successful verification and exclude pinned/recovery backups.
- SAV-05 P1: cloud-save conflict warnings, missing drive, locked files and partial backups; no automatic cloud disable or forced overwrite. Clearly warn local same-disk backup is not disaster recovery.
- Acceptance: test round-trip hashes, locked files, disk full, interrupted restore, missing target, malicious path and crash recovery using fixtures only. No data loss or falsely successful partial restore.

### 3.3 Optional Game Boost (BST)
Rev 2.1: implemented after Monitoring, Advisor and Displays (see roadmap). Any Boost action must be measurable with Monitoring; no unmeasured performance claims.
- BST-01 P0: global/per-game mode and deny-by-default policy above, explicit action-level consent and dry-run preview. Default monitoring only. No profile auto-applied at install.
- BST-02 P0: optional Windows power plan, graceful close of user allowlisted applications with confirmation, launch companion apps. No force kill by default; never close security/system/launcher-critical processes.
- BST-03 P0: journal intended changes before mutation, snapshot previous values, verify applied state, reverse-order compensation, recover on restart. One global optimization lease at a time; other sessions can still be tracked. Compare current value to GCC-applied value before restoration; flag external changes rather than overwrite.
- BST-04 P1: safe process priority (never Realtime), conditional rules, performance comparison; affinity or vendor-specific controls P2 only after PoC and permission. No RAM cleaners, security disabling, arbitrary registry tweaks, overclocking or claims of guaranteed FPS gains.
- Acceptance: monitor-only and global deny produce zero native mutation calls, including external launches; failure after every action restores reversible values; denied elevation leaves system intact; concurrent games cannot fight over global state.

### 3.4 Session Tracking & Analytics (ANA)
- ANA-01 P0: session start/end, source GCC/external, process identity PID + creation time + executable path (unelevated: `PROCESS_QUERY_LIMITED_INFORMATION`), detection by adaptive process polling (no admin-only WMI start traces), heartbeat and interrupted-session recovery. Sleep/resume and clock changes handled using monotonic elapsed time where possible.
- ANA-02 P0: total playtime, session history, daily/weekly/monthly reports; avoid double counting imported historical playtime; explicit distinction between imported baseline and GCC-tracked sessions.
- ANA-03 P1: activity calendar, genre/platform summaries, editable sessions with audit trail, estimated AFK/active time (not guaranteed, account for controller/cutscenes), CSV/JSON export, optional cost per hour P2.
- Acceptance: launcher exit does not terminate actual game session; PID reuse and reboot handled; concurrent sessions have clear per-game vs wall-clock aggregate semantics.

### 3.5 Mod Manager (MOD)
Rev 2.1 scope: the first release supports exactly one game-specific adapter selected after PoC. Generic ZIP staging/deploy is an internal primitive, not a universal compatibility promise. Dedicated tools (Mod Organizer 2, Vortex, r2modman) remain the recommendation for unsupported games.
- MOD-01 P0: local ZIP import, validated extraction to staging, explicit target mapping, manifest, original file hashes, safe deploy/undeploy, conflict preview.
- MOD-02 P0: track file ownership and layered changes; removing one mod preserves others; detect external modifications and refuse silent overwrites; operation journal and recovery.
- MOD-03 P1: mod versions, enabled state, profiles, load order and dependency metadata, game-specific adapter for first supported game selected after PoC; vanilla profile; import/export.
- MOD-04 P2: Nexus Mods/mod.io only through permitted interfaces and licensing; no arbitrary scripts/executable auto-execution. Warn about multiplayer/anti-cheat risks. No universal compatibility promises.
- Acceptance: repeated deployment/undeployment returns clean fixture to original hashes; conflicting mods, game update, interrupted copy and malicious ZIP (traversal, reparse points, decompression bomb) handled.

### 3.6 Performance & Hardware Monitor (MON)
- MON-01 P0: read-only CPU/GPU/RAM/VRAM utilization, GPU temperature when supported, FPS/frame time via PresentMon. Missing data is null/unavailable, never zero substituted. Explicit start/stop and permission handling.
  - Default sources are driverless and unelevated: PDH counters (CPU, `GPU Engine`, `GPU Adapter Memory`), DXGI adapter info, NVML (NVIDIA) / ADLX (AMD) when installed.
  - CPU temperature is unavailable by default (no reliable driverless source). LibreHardwareMonitor is P2, opt-in only, with an explicit warning that it loads a kernel driver, requires admin and may conflict with anti-cheat.
  - PresentMon ETW requires admin or Performance Log Users membership. The main app never runs elevated; access via one-time user-approved group membership or an on-demand elevated PresentMon process (decided in Phase 0).
- MON-02 P1: session summaries, average FPS, 1% and 0.1% lows, P95/P99 frame time, stutter events, temperature warnings, GPU busy, clocks/power/fans if available, second-monitor dashboard. Define metric semantics and sample coverage; record provider version.
- MON-03 P1: comparison across same game/build/scene/settings; per-session data export; optional raw frame capture; five-second persisted telemetry summaries, ~1 second UI updates. No per-frame DB writes by default. Stop idle collectors. Overlay P2 only if non-injection and safe.
- Acceptance: compare supported readings with independent tool; test missing sensors, permissions, multiple GPUs, frame generation metadata, dropped samples; benchmark GCC overhead.

### 3.7 Game Files & Storage (STR)
- STR-01 P0: disk capacity, installation size, save/config/log/mod/screenshot locations, Explorer open. Cancellable background scans, no following junctions by default, avoid double counting shared files.
- STR-02 P1: backup/mod/archive usage, orphan candidates with confidence and explanation, explicit cleanup preview and recoverable deletion where supported. Never infer safety solely from folder name; no auto-delete saves.
- STR-03 P2: game migration delegated to platform's supported flow; no naive directory move; duplicate detection, screenshot/video management.
- Acceptance: inaccessible paths and disconnected disks handled; no writes during scans; destructive actions require preview/confirmation and verified allowed paths.

### 3.8 Game Notes & Progress (NTS)
- NTS-01 P0: per-game Markdown notes, session links, tasks/checklists, last-played context. Sanitize rendering; no arbitrary HTML execution.
- NTS-02 P1: show latest note before launch, optional post-session prompt, screenshots/attachments, guide URLs, search, Markdown export; save snapshot association P2.
- Acceptance: notes persist and survive rescans/restarts; notes never block launch; no game memory inspection.

### 3.9 Game Update & Mod Compatibility (UPD)
- UPD-01 P0: installed build tracking from supported platform metadata, change history, mod file hash drift, launch warning when review needed.
- UPD-02 P1: pending updates where platform exposes reliable information; patch notes links; pre-update backup best effort only, regular backups remain primary protection.
- UPD-03 P1: compatibility status `COMPATIBLE` only with explicit evidence, `INCOMPATIBLE` with evidence, `NEEDS_REVIEW` after changes, `UNKNOWN` otherwise; source and build version displayed. Mod updates P2 via supported providers.
- Acceptance: simulated build changes mark relevant mods for review without false compatibility claims; externally updated games detected on rescan; no blocking launcher updates by default.

### 3.10 Multi-Monitor Profiles (DSP)
- DSP-01 P0: read-only monitor enumeration, identity, bounds, DPI, resolution and refresh rate; hotplug handling. Use QueryDisplayConfig and monitor APIs; no display changes by default.
- DSP-02 P1: opt-in per-game window placement and companion apps; second-monitor performance dashboard; snapshot and restore window placement where possible. Handle mixed DPI, negative coordinates, disconnected monitors; normal/borderless windows first.
- DSP-03 P2: resolution/refresh/HDR controls only with separate consent, timed confirmation and automatic rollback; exclusive fullscreen may not be movable.
- Acceptance: two-monitor test, unplug/replug, mixed DPI, failed placement; monitoring-only/default policy performs zero display writes.

### 3.11 Game Performance Advisor (ADV) — independent, read-only by default
Purpose: help the user find the highest graphics quality that sustains a user-defined FPS target on their actual hardware. Rev 2.1: the first releases are a **local Benchmark Lab** — the user measures configurations, GCC classifies each run against the target and ranks measured configurations. Pre-play recommendations are shown only when real evidence exists (imported dataset or previous local measurements); requirements data is a compatibility hint and never produces FPS numbers. It is not a booster and must not require Boost or an LLM.

**Inputs (P0):** selected game/installation, target FPS presets 30/60/90/120/144/180/240 or custom positive value (validated), output resolution (native, 1080p, 1440p, 4K/custom), display refresh, quality preference (quality/balanced/performance), tolerance for upscaling/frame generation/ray tracing, optional temperature/power limits. Detect CPU model/core topology, GPU(s)/active render adapter, VRAM, RAM, OS, driver, display, game build, graphics API and game config where supported. Allow manual correction; never infer unknown settings from device model alone.

**Outputs (P0/P1):** hardware requirements comparison (minimum/recommended, source and date; not FPS predictions); candidate presets and per-setting recommendations when adapter/evidence supports them; expected FPS range if defensible; average and 1% low estimates or measured values clearly separated; frame budget 1000/target FPS ms; target compliance, CPU/GPU/memory/thermal bottleneck hypotheses, expected image-quality trade-offs, confidence and provenance. Compare alternatives (native/upscaling, RT, frame generation, presets). If target cannot be supported by available evidence, say unknown or suggest lower target/resolution with explanation. Never invent benchmark numbers or universal per-setting effects. Display refresh mismatch warning without changing refresh rate or enforcing FPS cap.

**Evidence tiers:**
1. Requirements-only: compatibility hints, no precise FPS. Minimum/recommended requirements usually do not specify actual settings or FPS. No structured official source is assumed (e.g. Steam store data is unofficial and free-form HTML); manual entry is the baseline.
2. External benchmark estimates: only licensed/authorized datasets or manual CSV/JSON imports; exact source URL, date, game build, driver, CPU/GPU, resolution, preset, upscaler, FG, scene and metric semantics. No scraping behind auth, no undocumented vendor API assumptions. Match exact configurations first; similar hardware interpolation only with validated model, visible uncertainty, and holdout error testing. Sparse or incompatible data returns Unknown. No comprehensive free benchmark API assumed.
3. Local measured: PresentMon and sensor capture for actual hardware and exact recorded configuration. Highest confidence only for matching build/driver/settings/scene and valid coverage. Distinguish measured results from predictions of untested settings; stale after relevant changes.

**Benchmark workflow (P0/P1):** user chooses game and goal, snapshots settings read-only or enters them manually; warmup, then user runs built-in benchmark or repeatable gameplay segment, explicitly starts/stops capture. Default suggested test 60–120 seconds after warmup, repeat >=3 comparable runs for stronger confidence; report sample duration, dropped frames, scene variability and invalid runs. Exclude loading/menu only with explicit markers or documented rules. Capture game process/swapchain and active GPU; record frame-time data or suitable distribution summaries, CPU/GPU utilization, temperature and throttling signals. User changes settings manually; repeat controlled tests, changing one meaningful variable at a time. Compare matched runs, persist candidate settings and best validated profile. Built-in automated benchmark invocation only for supported games and explicit user consent; no gameplay input injection. Optional future Apply Settings button must show exact diff, backup config, require global and per-action permission, game closed if needed, validate and support rollback. Recommendation acceptance alone never grants permission.

**Stability definition:** frame budget B=1000/target FPS. Example configurable default stable criteria: average rendered FPS >= target, 1% low >= 0.9*target, >=95% valid rendered frames within 1.1*B, P99 frame time <=1.25*B, no sustained thermal throttling in supported telemetry; label thresholds as product policy, not universal definition. Show separate delivered/displayed FPS where reliable, generated frames and base/rendered FPS; do not mix incompatible metric types. Define 1% low as 1000 divided by mean of slowest 1% valid frame times (document method, minimum sample count); P99 is frame-time percentile, not interchangeable. If frame provenance unavailable, explicitly label unknown; FG cannot silently satisfy native/rendered target. Report actual sample distribution and uncertainty; no promise of stability in every scene. Use consistent treatment of FPS cap/VSync and measurement method across comparisons. Rev 2.1: FPS cap, VSync and frame-generation state are mandatory run metadata (value or explicit Unknown). Runs with an active cap at or below the target cannot demonstrate headroom; their headroom is reported as Unknown and they cannot outrank uncapped runs on performance margin.

**Recommendation algorithm:** deterministic rules initially, not AI. Filter incompatible candidates; rank measured settings that pass user target and constraints by user quality preference and documented quality weights; use conservative margin for estimates; present Pareto trade-offs rather than claiming global optimum. If no candidate passes, report closest measured results, bottleneck hypotheses and testable next changes. GPU saturation or GPU Busy close to frame time may suggest GPU limitation; CPU core load and low GPU busy may suggest CPU/engine limitation; frame caps, streaming, shader compilation, background load, thermal and VRAM pressure can confound. Never diagnose from one metric alone. Texture quality primarily affects memory pressure in many games but game-specific evidence is required; no fixed generic FPS multiplier. Higher confidence requires repeated matched local runs. Do not apply any changes while analyzing.

**Provider architecture:** `HardwareInventoryProvider`, `GameRequirementsProvider`, `BenchmarkDataProvider`, `GameSettingsAdapter`, `TelemetryProvider`, `RecommendationEngine`. Capability flags for read config, write config, known settings schema, built-in benchmark and source coverage. Generic manual preset workflow works without a game-specific adapter. Initial implementation: local benchmark + manual settings + CSV import; add game-specific read-only adapters and external data only after validation. Rev 2.1: these provider names are conceptual; start with a pure `evaluate` function and the telemetry source, and introduce a provider interface only when a second implementation exists. Vendor optimization tools are reference products, not assumed accessible APIs.

**Acceptance:** custom target changes frame budget/criteria; missing data produces Unknown not invented estimates; advice works when Boost is disabled; zero OS/game config writes in default mode; matched local tests rank profiles correctly; stale build/driver invalidates measured confidence; generated and rendered frames are distinguished or marked unknown; synthetic stable/unstable traces correctly classified; permissions denied does not block read-only advice; UI shows source/date/conditions and uncertainty. Benchmark CSV imports validate schema, units, provenance and size.

## 4. Architecture

Modular monolith with React presentation, typed Tauri IPC, Rust application/domain services, platform/native/external adapters, SQLite persistence. No microservices or general-purpose shell endpoint. Modules do not directly orchestrate each other; lifecycle engine coordinates jobs through explicit commands/events. Domain events may be in-memory for UI, but critical operations and recovery state are persisted before mutations. Use cancellation, bounded queues, per-installation file locks and one global mutation lease. Read-only telemetry/recommendation logic cannot acquire mutation capabilities. Central policy guard checks global and game/action consent immediately before every native mutation, including helpers; test with fake native adapters. Operation journal and the global mutation lease are introduced with the first mutating module (journal: Saves restore; lease: Boost), not earlier.

### Privilege model (Rev 2.1)
The main application always runs unelevated (an elevated parent would launch games elevated and require UAC on every start). Features requiring elevation are isolated: PresentMon via Performance Log Users membership (user-approved, one-time) or an on-demand elevated PresentMon process. No persistent privileged service or kernel driver by default.

### Lifecycle
`Idle -> Preparing -> Launching -> Running -> Finalizing -> Completed -> Idle`; failures -> `Recovering -> Idle/RecoveryRequired`. Pre-launch: optional save snapshot, mod/update warnings, action preview, apply ONLY authorized actions, launch. Running: match actual process, session tracking, optional read-only telemetry and advisor capture; opt-in window placement. Exit: finalize metrics, wait for save stability and backup if enabled, restore reversible system changes even if backup fails, show optional notes prompt. External launch skips pre-launch and does not apply mutations by default; optional explicitly configured safe actions only. Concurrent games have independent sessions but one global optimization lease. Startup reconciles operation journal, detects live processes and prompts for unresolved recovery. Closing applications is not transactionally reversible; disclose before action. Use compare-and-restore and journal intent to handle crash between mutation and acknowledgement.

### Interfaces (conceptual)
`GamePlatformAdapter { detectInstalled, launch, installationInfo, capabilities }`; `SaveProvider { discover, previewBackup, backup, verify, previewRestore, restore }`; `ProcessDetector { enumerate, match, observe }`; `NativeAction { preview, snapshot, apply, verify, compensate }`; `TelemetryProvider { capabilities, start, stop, samples }`; `GameSettingsAdapter { schema, read, validate, previewDiff, optionalApply }`; `BenchmarkDataProvider { query, provenance, capabilities }`; `RecommendationEngine { evaluate, rank, explain }` (pure/read-only). Typed IPC: getGames, scanLibrary, launchGame, getActiveSessions, getSaveHistory, previewRestore, confirmRestore, getHardwareInventory, setPerformanceGoal, startBenchmark, stopBenchmark, compareBenchmarks, getRecommendations, previewProfile, confirmProfile, cancelJob. IDs validated server-side; never trust frontend paths, commands or capability claims.

## 5. Proposed stack (validate in Phase 0)

Tauri 2, React + TypeScript + Vite, Tailwind/shadcn UI, Lucide, React Router, Zustand for client UI state, TanStack Query for async IPC, Recharts, i18next. Rust + Tokio + windows-rs, sysinfo where useful, rusqlite SQLite, Serde, tracing. Ludusavi CLI sidecar for save management (`--api` JSON output), PresentMon console for FPS/ETW (CSV output; version-pinned column contract tests), PDH/DXGI/NVML/ADLX for sensors. Rev 2.1: no .NET helper and no LibreHardwareMonitor by default (see MON-01). Prefer documented versioned JSON/NDJSON over stdout parsing when available; pin binaries, verify hashes and licenses; avoid multiple collectors duplicating work. No assumption that elevated sensors/ETW work on every machine. Do not ship privileged helper until PoC establishes need; narrowly scoped IPC and authenticated local endpoint if used. NSIS/MSI installer, Vitest/React Testing Library, Rust unit/integration tests, Windows CI where appropriate. Consider all-C# alternative if Rust/helper integration fails PoC; document ADR and request approval before changing stack.

## 6. Persistence and file layout

SQLite migrations, foreign keys enabled, transactions, WAL where appropriate, UTC timestamps plus local display, explicit schema versions. Tables (create as features arrive): `games`, `game_installations` (unique platform/external ID where present), `game_executables`, `game_sessions`, `game_notes`, `game_tasks`, `save_locations`, `save_policies`, `save_backups`, `performance_profiles`, `performance_profile_actions`, `session_metrics`, `telemetry_samples`, `mods`, `mod_versions`, `mod_profiles`, `mod_profile_items`, `mod_files`, `game_versions`, `display_profiles`, `display_profile_rules`, `operations`, `operation_steps`, `system_snapshots`, `notifications`, `app_settings`. Keep game identity separate from installation. Additional Advisor tables: `hardware_snapshots` (hardware/driver/OS fingerprint), `performance_goals` (FPS/resolution/preferences), `graphics_config_snapshots` (schema/build, exact settings or unknown flags), `benchmark_sources` (origin/license/date), `benchmark_runs` (installation, hardware/config/build/scene, timestamps, duration, validity), `benchmark_metrics` (rendered/displayed FPS, lows, percentiles, compliance, coverage), `benchmark_imports`, `recommendations` (goal, settings, evidence refs, estimated range nullable, confidence, explanation, algorithm version, stale reason). Do not store fake values for missing fields. Store raw frame capture in bounded files only when explicitly needed; aggregate DB rows; retention user configurable. Session metrics not recomputed from five-second averages for 1% lows. Operations store intent, original/applied state, status, error and recovery info. Typical statuses PENDING/APPLYING/APPLIED/ROLLING_BACK/ROLLED_BACK/FAILED/RECOVERY_REQUIRED.

Repository (repository root is the project root):
```
CLAUDE.md (agent rules; section 10)
docs/ (this spec, adr/, TECHNICAL_POC.md, validation reports)
src/ (app, components, features/<module>, services/ipc, hooks, stores, types, locales)
src-tauri/src/ (commands, core/{lifecycle,events,jobs,recovery,policy}, modules/<module>, adapters/{platforms,windows,external}, database,error)
src-tauri/migrations/  src-tauri/capabilities/  src-tauri/binaries/
tests/fixtures/  tests/integration/  tests/e2e/  scripts/
```
Folders are created only when they receive real code.
Data root `%LOCALAPPDATA%\GameControlCenter\` with database, cache, config, logs, backups, mods/archives, mods/staging, recovery, telemetry, benchmarks. User-selectable backup/archive destinations. No unnecessary empty modules or premature abstraction. Preserve user data on upgrade/uninstall unless separately confirmed.

## 7. Security, performance and risk register

Least privilege; no unrestricted Tauri shell/filesystem capability. Validate canonical paths and allowed roots, Windows junctions/reparse points, symlinks, TOCTOU risks, archive size/count/path traversal; avoid executing imported scripts. Verify binaries and redistribution licenses, credentials via Windows credential storage rather than plaintext DB. Sanitize Markdown and remote metadata, restrict URL schemes. Never disable antivirus/anti-cheat, inject DLLs, modify memory, overclock, alter security services. Use supported platform interfaces. Log without secrets; local data only unless explicit external request. Safety backups and operation journals verified before destructive steps; recovery warnings are actionable. Fail closed on ambiguous ownership or permissions.

Risks: save corruption (verified snapshots/rollback); mod overlap and external updates (ownership hashes/manifest); global setting races (policy, lease, compare-and-restore); process misidentification (PID+creation+path); cloud conflicts (best effort detection/explicit user control); anti-cheat (read-only ETW and no injection, no universal guarantee); hardware gaps (capabilities/null); benchmark scarcity (manual/local evidence, Unknown); inaccurate FPS estimates (provenance, matched runs, uncertainty); vendor/launcher changes (adapters/contract tests); monitor disconnect (safe fallback); third-party licensing (review before distribution). No actual Windows tests have been run for this specification.

Initial measurable targets, not guarantees: cold launch <3s; idle average CPU <1%, background gaming CPU <2%; idle total process-tree RAM target <150 MB including WebView2 (provisional: WebView2's multi-process runtime alone may consume most of this; measure in Phase 0 and revise); GCC-induced FPS overhead <2% in controlled repeated tests; process detection 1–5s; >=2000 library entries; normal DB queries <100ms. Adaptive polling, batch writes, bounded queues, no expensive disk scans on UI thread, stop unused telemetry. Document test hardware/method and actual results.

## 8. Development roadmap and gates

Do not move to next phase without review of tests and blockers. Every phase includes UI as needed, errors/cancellation, security, migration and documentation. P0 is per module, not all first release.

| Phase | Deliverables | Gate |
|---|---|---|
| 0 Technical PoC | minimal Tauri app, Steam scan, controlled process tracking, SQLite, Ludusavi fixture round-trip, PresentMon sample + privilege matrix, driverless hardware inventory/sensors, read-only monitor enum, default-deny policy with fake adapters, frame-metric/stability evaluation on synthetic traces; no power plan/window movement tests; assess benchmark capture metadata and licenses | real Windows validation or explicit NOT TESTED and reproducible procedure; pass/fail per integration; ADR stack decision |
| 1 Foundation | routing, themes, localization, IPC, DB migrations, logs, tray, policy guard, jobs, tests | app starts, persists settings, default denies mutations, CI passes |
| 2 Library | Steam/manual scan, game detail, launch, matching, metadata | idempotent scan and actual launch verified |
| 3 Sessions/Analytics | session tracking, external launches, recovery, reports/export | process lifecycle, reboot, concurrent sessions correct |
| 4 Saves | detect, backup/restore preview, verification, retention, operation journal | fixture hash round-trip and failure tests; v0.1 usable MVP |
| 5 Monitoring | PresentMon + driverless sensors, live charts, session summaries, export | supported metrics independently checked, overhead measured |
| 6 Benchmark Lab / Advisor | hardware inventory, goals, manual settings, benchmark capture, stability engine, comparisons, CSV import, recommendation provenance | unknown data not fabricated, stable/unstable fixtures, read-only with Boost absent, local repeat tests |
| 7 Storage/Notes | file inspector, disk usage, cleanup preview, notes/tasks | no scan writes, safe cleanup, persistence |
| 8 Displays | monitor detection, optional placement, dashboard, recovery | mixed DPI/hotplug; no default mutation |
| 9 Lifecycle/Boost | opt-in profiles, action preview, mutation lease, recovery; effect measured via Monitoring | default read-only zero mutation test, crash at each step, rollback; no unrelated system edits |
| 10 Mods | staging, manifests, conflict detection, deploy/rollback, single game-specific adapter | original hash preserved, external modifications blocked |
| 11 Platforms/Updates | Epic/GOG/Xbox/EA/Ubisoft/Battle.net incrementally, build tracking, mod compatibility, optional accounts | per-platform capability matrix and tests; no false update/compatibility status |
| 12 Advisor expansion/release | permitted external benchmark providers if available, game-specific read-only settings adapters; installer, migration, performance/security/license review | clean Windows install/upgrade, complete regression, unsupported features clearly documented; external provider absence not a release blocker for local Advisor |

## 9. Test strategy and definition of done

Unit tests: parsing, policies, calculations, ranking, state transitions; integration: DB/filesystems/typed adapters; contract tests: pinned sidecar outputs; E2E: actual flows; failure injection at every destructive step; Windows validation for APIs and permissions; controlled performance tests; security tests for untrusted archives/paths/IPC. Explicit tests: default monitoring-only and global kill switch zero mutations across all modules; revocation and recovery; data missing/stale; frame generation separation; cap/VSync/invalid sample handling. Use disposable fixture directories, never real user saves for destructive testing. Report commands and actual output; distinguish passed, failed, skipped, not tested. Do not claim hardware compatibility based only on mock tests. Definition of done: requested acceptance criteria met, no regressions, security addressed, docs and migrations updated, no unrelated changes. User review before major architecture changes or real system mutations.

## 10. Agent working rules (mirrored in CLAUDE.md)

Read this specification and inspect repository first. Implement only requested phase, propose concise plan, prioritize root cause, prefer minimal focused changes, no unnecessary dependencies or speculative abstractions. Use English identifiers/code/comments and Turkish explanations. Verify native APIs and CLI args in official docs for pinned version. Never fabricate working integrations, performance numbers or test results. No arbitrary commands from user input. No auto-enable optimization, no silent system/game config changes, no bypass of central policy. Keep measured/estimated/unknown separate. Request approval for real system changes and major architecture changes; report blockers instead of hiding them. After each task: implemented features, modified files, decisions, tests and actual results, known limitations, risks, next recommended phase. Stop at current phase gate.

## 11. First agent task (copy as prompt)

Read this entire specification. Inspect the repository. Implement Phase 0 only: create minimal Tauri 2 + React/TypeScript PoC, scan Steam metadata, observe controlled process, store session in SQLite, validate Ludusavi backup/restore on temporary fixtures, attempt PresentMon capture and confirm frame metric semantics and privilege requirements, read available hardware sensors through driverless sources only (no LibreHardwareMonitor), enumerate monitors without changing settings. Prove central default-deny mutation policy using fake adapters. Do not change real Windows power/display settings without my explicit approval; provide reproducible manual validation instructions if needed. Evaluate feasibility of local benchmark advisor, exact hardware/config provenance and missing data handling; do not build production UI or remote benchmark scraping. Write docs/TECHNICAL_POC.md with per-integration PASS/FAIL/NOT TESTED, reproducible procedures, dependency versions, license findings, architecture trade-offs and unresolved risks. Do not proceed to Phase 1 without review. Explain in Turkish; code in English.

## 12. Official references and unresolved decisions

- Tauri v2: https://v2.tauri.app/ — verify sidecar/capability docs for selected version.
- Windows API: https://learn.microsoft.com/en-us/windows/win32/ — verify process, power, display APIs.
- Ludusavi CLI: https://github.com/mtkennerly/ludusavi/blob/master/docs/cli.md — backup/restore adapter reference.
- PresentMon: https://github.com/GameTechDev/PresentMon and https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md — capture metrics; check semantics/version/support.
- LibreHardwareMonitor: https://github.com/LibreHardwareMonitor/LibreHardwareMonitor — sensor helper candidate.
- Playnite: https://github.com/JosefNemec/Playnite — platform adapter reference, not mandatory dependency.
- NVIDIA optimal settings reference: https://nvidia.custhelp.com/app/answers/detail/a_id/3191 — comparable product concept, not an assumed API or benchmark dataset.

Unresolved: exact pinned versions, PresentMon privilege path (group membership vs on-demand elevation) and capture mode, redistribution terms, initial game-specific adapter, external benchmark dataset licensing/availability, Windows 10 support matrix and measured resource targets. Do not assume access to NVIDIA/AMD recommendation APIs or comprehensive benchmark databases. The first functional Advisor must work with local benchmark measurements and manual inputs even with no external data. No implementation or hardware validation is claimed here.
