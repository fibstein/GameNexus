import { invoke } from "@tauri-apps/api/core";

// Phase 0: response payloads are shown as raw JSON, so they are typed as `unknown` here.
// Typed DTOs (or generated bindings) come with Phase 1 when real screens consume them.
export const ipc = {
  getPocInfo: () => invoke<unknown>("get_poc_info"),
  scanSteam: () => invoke<unknown>("scan_steam"),
  listSessions: () => invoke<unknown>("list_sessions"),
  runControlledSession: () => invoke<unknown>("run_controlled_session"),
  getHardwareInventory: () => invoke<unknown>("get_hardware_inventory"),
  sampleUtilization: () => invoke<unknown>("sample_utilization"),
  listMonitors: () => invoke<unknown>("list_monitors"),
  evaluateSyntheticTrace: (kind: "steady" | "stutter", targetFps: number) =>
    invoke<unknown>("evaluate_synthetic_trace", { kind, targetFps }),
};
