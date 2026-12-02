# ADR-001: Application stack

- Status: Proposed (pending Phase 0 gate review)
- Date: 2026-12-02

## Context

GCC is a Windows desktop app that needs a React UI, many Win32 APIs (process, display, DXGI,
PDH, registry), and two external CLIs (Ludusavi, PresentMon). Spec Rev 2.0 proposed Tauri 2 + Rust
with an optional .NET helper for LibreHardwareMonitor. The developer's main background is
React/TypeScript and Java.

## Options

| Option | Pros | Cons |
|---|---|---|
| Tauri 2 + Rust | Built-in IPC, capability-based security, tray, installer; windows-rs covers all needed Win32 APIs; small runtime | Rust learning curve for review; WebView2 memory cost |
| .NET 8/9 host + WebView2 + React | C# close to Java; LibreHardwareMonitor in-process | Hand-built IPC bridge, typing and security model; more plumbing code |
| Electron | Familiar JS ecosystem | Highest memory use; native access via addons |

## Decision

Tauri 2 + Rust, **without** LibreHardwareMonitor/.NET helper (spec Rev 2.1, R1). Removing LHM
removes the only component that required .NET, which was the main argument for the C# option.

Pinned in Phase 0: Tauri 2.13 / tauri-build 2.8, windows-rs 0.61, rusqlite 0.43 (bundled SQLite),
React 19, Vite 8, TypeScript 6. windows-rs 0.61 was chosen over the newest release because its API
was verified in this PoC; upgrading is a separate, explicit task.

## Consequences

- All native code is Rust; Windows-only modules are `#[cfg(windows)]` and type-checked from Linux
  with `cargo check --target x86_64-pc-windows-gnu`, executed on the Windows CI runner and the
  developer's machine.
- CPU temperature is unavailable by default.
- Revisit if: WebView2 idle memory is far above target after measurement, or a required
  integration proves impossible from Rust.
