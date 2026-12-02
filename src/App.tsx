import { useState } from "react";
import { ipc } from "./services/ipc";
import "./App.css";

type Result = { status: "idle" | "running" | "ok" | "error"; output?: string };

function Probe({ title, note, run }: { title: string; note: string; run: () => Promise<unknown> }) {
  const [result, setResult] = useState<Result>({ status: "idle" });

  async function execute() {
    setResult({ status: "running" });
    try {
      setResult({ status: "ok", output: JSON.stringify(await run(), null, 2) });
    } catch (e) {
      setResult({ status: "error", output: String(e) });
    }
  }

  return (
    <section className="probe">
      <header>
        <h2>{title}</h2>
        <button onClick={execute} disabled={result.status === "running"}>
          {result.status === "running" ? "Running…" : "Run"}
        </button>
      </header>
      <p className="note">{note}</p>
      {result.output && (
        <pre className={result.status === "error" ? "error" : undefined}>{result.output}</pre>
      )}
    </section>
  );
}

export default function App() {
  const [target, setTarget] = useState(60);

  return (
    <main>
      <h1>Game Control Center — Phase 0 diagnostics</h1>
      <p className="note">
        Technical PoC only. Every probe is read-only except "Controlled session", which runs a
        loopback ping and records the session in GCC's own database. No system settings are changed.
      </p>
      <Probe title="App info & default policy" note="Schema version, data directory, policy guard decisions with defaults." run={ipc.getPocInfo} />
      <Probe title="Steam library scan" note="Reads libraryfolders.vdf and appmanifest files." run={ipc.scanSteam} />
      <Probe title="Controlled session" note="Spawns PING.EXE, detects start/exit via process snapshots, stores the session." run={ipc.runControlledSession} />
      <Probe title="Stored sessions" note="Last 50 sessions from SQLite." run={ipc.listSessions} />
      <Probe title="Hardware inventory" note="CPU, RAM, OS build, DXGI adapters. Missing values are null." run={ipc.getHardwareInventory} />
      <Probe title="Utilization sample (1 s)" note="PDH counters, no driver, no elevation." run={ipc.sampleUtilization} />
      <Probe title="Monitors" note="QueryDisplayConfig + GetMonitorInfo + GetDpiForMonitor. Read-only." run={ipc.listMonitors} />
      <section className="probe">
        <header>
          <h2>Stability engine (synthetic traces)</h2>
          <label>
            Target FPS{" "}
            <input type="number" min={1} max={1000} value={target} onChange={(e) => setTarget(Number(e.currentTarget.value))} />
          </label>
        </header>
        <p className="note">Synthetic, clearly not measured data. Validates the classification logic only.</p>
      </section>
      <Probe title="→ Steady trace (7 ms frames)" note="Expected: stable for targets up to ~142 FPS." run={() => ipc.evaluateSyntheticTrace("steady", target)} />
      <Probe title="→ Stutter trace (12 ms + 60 ms hitch every 20th frame)" note="Expected: unstable." run={() => ipc.evaluateSyntheticTrace("stutter", target)} />
    </main>
  );
}
