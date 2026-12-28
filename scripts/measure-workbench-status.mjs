// Measures the read-only `status` path of the unattended-safety, playback
// checkpoint and session-evidence commands on the real desktop host: per-poll
// SQLite writes to the settings table plus command latency. Used as evidence
// for the "read-only status must not write" fixes (stage 6 and follow-up).
//
// Usage:
//   node scripts/measure-workbench-status.mjs [--out <dir>] [--polls 12] [--exe <path>]
// Requires a built nai-workbench.exe and NAI_WEBVIEW2_EXTRA_ARGS when the
// WebView2 sandbox stalls in non-interactive sessions (e.g. --no-sandbox).
import {DatabaseSync} from 'node:sqlite';
import fs from 'node:fs';
import path from 'node:path';
import {
  Cdp, cleanupLaunch, launchWebView2, option, sleep, waitForShell, waitForTarget,
} from './lib/workbench-harness.mjs';

const polls = Number(option('--polls', '12'));
const out = path.resolve(option('--out', 'target-windows/tmp/workbench-status-write'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-workbench.exe'));
const COMMANDS = [
  {command: 'unattended_safety', key: 'workbench.unattended_safety'},
  {command: 'playback_checkpoint_command', key: 'workbench.playback_checkpoint'},
  {command: 'session_evidence', key: 'workbench.session_evidence'},
];
const TAURI_READY = `!!(window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke && document.querySelector('#side .rail'))`;
const round = value => +value.toFixed(3);

fs.mkdirSync(out, {recursive: true});
const launch = launchWebView2({exe, prefix: 'nai-measure-'});
const port = await launch.portPromise;
const child = launch.spawnHost(port);

function readUpdated() {
  const db = new DatabaseSync(path.join(launch.dataRoot, 'nai.db'), {readOnly: true});
  try {
    const rows = db.prepare('SELECT key, updated_at FROM settings WHERE key LIKE ?').all('workbench.%');
    return Object.fromEntries(rows.map(row => [row.key, row.updated_at]));
  } finally {
    db.close();
  }
}

try {
  const target = await waitForTarget(port, t => (t.url || '').includes('workbench'), 30000);
  const cdp = await Cdp.connect(target.webSocketDebuggerUrl, 20000);
  await waitForShell(cdp, 30000, TAURI_READY);
  const invoke = (command, action) => cdp.evaluate(`(async () => {
    const t0 = performance.now();
    try {
      const value = await window.__TAURI__.core.invoke(${JSON.stringify(command)}, {request: {action: ${JSON.stringify(action)}}});
      return {ok: true, ms: performance.now() - t0, keys: Object.keys(value || {})};
    } catch (error) {
      return {ok: false, ms: performance.now() - t0, error: String(error)};
    }
  })()`);
  const reports = [];
  for (const item of COMMANDS) {
    for (let i = 0; i < 3; i++) await invoke(item.command, 'status');
    const latencies = [];
    let failures = 0;
    let writes = 0;
    let previous = readUpdated()[item.key] ?? null;
    const firstUpdatedAt = previous;
    for (let i = 0; i < polls; i++) {
      const started = Date.now();
      const result = await invoke(item.command, 'status');
      latencies.push(result.ms);
      if (!result.ok) failures++;
      const current = readUpdated()[item.key] ?? null;
      if (current !== previous) writes++;
      previous = current;
      await sleep(Math.max(0, 1000 - (Date.now() - started)));
    }
    latencies.sort((a, b) => a - b);
    reports.push({
      command: item.command,
      key: item.key,
      polls,
      failures,
      updated_at_first: firstUpdatedAt,
      updated_at_last: readUpdated()[item.key] ?? null,
      writes_during_polls: writes,
      latency_ms: {
        min: round(latencies[0]),
        p50: round(latencies[Math.floor(latencies.length * 0.5)]),
        p95: round(latencies[Math.min(latencies.length - 1, Math.floor(latencies.length * 0.95))]),
        max: round(latencies[latencies.length - 1]),
        mean: round(latencies.reduce((a, b) => a + b, 0) / latencies.length),
      },
    });
  }
  const summary = {
    generated_at: new Date().toISOString(),
    exe,
    reports,
    total_writes: reports.reduce((a, b) => a + b.writes_during_polls, 0),
  };
  const file = path.join(out, 'measure.json');
  fs.writeFileSync(file, JSON.stringify(summary, null, 2) + '\n');
  console.log(JSON.stringify(summary));
  console.log(`results: ${file}`);
  cdp.close();
} finally {
  cleanupLaunch({child, dirs: [launch.profile, launch.dataRoot]});
}
