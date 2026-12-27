// V6.1 P6 7.1/7.2 evidence: unattended-safety faults and evidence ledger on
// the real desktop host with an isolated data root.
//
// Launches the real `nai-v561-voice-workbench.exe` (WebView2 + Tauri invoke),
// drives `v561_unattended_safety`, `v561_session_evidence` and the memory
// `rollback` drill through CDP with the host wall clock, and physically
// kills/restarts the host between stages to verify persisted state.
//
// S01/S02 are pure host state machines behind commands; the fault kinds are
// injected through the command surface defined by the S01 contract. This
// script does not claim real audio-device, model or database faults.
//
// Usage:
//   node scripts/check-v561-p6-safety-evidence-real.mjs --out target-windows/tmp/v61-p6-safety-real
// Options:
//   --out <dir>    evidence dir (default target-windows/tmp/v61-p6-safety-real)
//   --exe <path>   desktop exe (default target-windows/build/debug/nai-v561-voice-workbench.exe)
//
// WebView2 extra args come from NAI_V561_WEBVIEW2_EXTRA_ARGS (e.g. --no-sandbox).
import {spawn, execFileSync} from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : fallback;
};
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p6-safety-real'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-v561-voice-workbench.exe'));
const dataRoot = path.join(out, 'data');
const extraArgs = (process.env.NAI_V561_WEBVIEW2_EXTRA_ARGS || '').trim();

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const {port} = server.address();
      server.close(() => resolve(port));
    });
  });
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    ws.addEventListener('message', event => {
      const msg = JSON.parse(event.data);
      if (msg.id && this.pending.has(msg.id)) {
        const {resolve, reject} = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
      }
    });
  }
  static async connect(wsUrl) {
    const ws = new WebSocket(wsUrl);
    await new Promise((resolve, reject) => {
      ws.addEventListener('open', resolve, {once: true});
      ws.addEventListener('error', () => reject(new Error('websocket connect failed')), {once: true});
    });
    return new Cdp(ws);
  }
  send(method, params = {}, timeoutMs = 20000) {
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) reject(new Error(`CDP timeout: ${method}`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: value => {
          clearTimeout(timer);
          resolve(value);
        },
        reject: error => {
          clearTimeout(timer);
          reject(error);
        },
      });
      this.ws.send(JSON.stringify({id, method, params}));
    });
  }
  async evaluate(expression, timeoutMs = 20000) {
    const result = await this.send('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true}, timeoutMs);
    if (result.exceptionDetails) throw new Error('evaluate failed: ' + (result.exceptionDetails.exception?.description || result.exceptionDetails.text));
    return result.result.value;
  }
  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

async function waitForTarget(port, accept, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  let lastError = '';
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      const targets = await response.json();
      const target = targets.find(t => t.type === 'page' && accept(t));
      if (target && target.webSocketDebuggerUrl) return target;
    } catch (error) {
      lastError = String(error?.message || error);
    }
    await sleep(250);
  }
  throw new Error('DevTools target not available: ' + lastError);
}

async function waitForShell(cdp, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const ready = await cdp.evaluate(`!!(window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke && document.querySelector('#side .rail'))`);
      if (ready) return;
    } catch {}
    await sleep(200);
  }
  throw new Error('night shell / tauri invoke did not become ready');
}

const checks = [];
function assert(name, condition, detail) {
  const entry = {name, ok: !!condition};
  if (!condition) entry.detail = detail;
  checks.push(entry);
  if (!condition) throw new Error(`${name}: ${JSON.stringify(detail)}`);
  return condition;
}
function expectOk(res, name) {
  assert(name, res && res.ok === true, res);
  return res.value;
}
function expectErr(res, name, code) {
  assert(name, res && res.ok === false && String(res.error || '').includes(code), res);
  return res.error;
}

async function launch(tag) {
  const port = await freePort();
  const profileDir = path.join(out, `webview2-${tag}`);
  fs.mkdirSync(profileDir, {recursive: true});
  const stderrPath = path.join(out, `run-${tag}.stderr.log`);
  fs.writeFileSync(stderrPath, '', 'utf8');
  const child = spawn(exe, ['--data-root', dataRoot], {
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      ...process.env,
      LOCALAPPDATA: profileDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  if (child.stderr) child.stderr.on('data', chunk => fs.appendFileSync(stderrPath, chunk));
  const target = await waitForTarget(port, t => (t.url || '').includes('v561-voice'), 30000);
  const cdp = await Cdp.connect(target.webSocketDebuggerUrl);
  await waitForShell(cdp, 30000);
  return {tag, child, cdp, port};
}

async function kill(session) {
  session.cdp.close();
  const exited = new Promise(resolve => session.child.once('exit', resolve));
  try {
    execFileSync('taskkill', ['/PID', String(session.child.pid), '/T', '/F'], {stdio: 'ignore'});
  } catch {}
  await Promise.race([exited, sleep(5000)]);
  await sleep(400);
}

async function invoke(session, command, payload) {
  const expression = `(async () => {
    try {
      const value = await window.__TAURI__.core.invoke(${JSON.stringify(command)}, ${JSON.stringify(payload)});
      return {ok: true, value};
    } catch (error) {
      return {ok: false, error: String(error)};
    }
  })()`;
  return await session.cdp.evaluate(expression, 20000);
}

const safety = (session, request) => invoke(session, 'v561_unattended_safety', {request});
const evidence = (session, request) => invoke(session, 'v561_session_evidence', {request});
const memory = (session, request) => invoke(session, 'v561_memory', {request});

const readSafety = async session => expectOk(await safety(session, {action: 'status'}), 'safety status');
const readEvidence = async session => expectOk(await evidence(session, {action: 'status'}), 'evidence status');

const preflight = (overrides = {}) => ({
  clock_valid: true,
  route_ready: true,
  authorized: true,
  content_available: true,
  call_cap_remaining: 10,
  ...overrides,
});

const policyOf = (overrides = {}) => ({
  media_lease_ms: 30000,
  fault_grace_ms: 300,
  human_exception_timeout_ms: 500,
  call_cap: 10,
  on_timeout: 'end',
  on_budget_exhausted: 'fallback',
  batch_authorized: false,
  ...overrides,
});

const beginRequest = (sessionId, policy, overrides, hardDeadlineMs) => ({
  action: 'begin',
  session_id: sessionId,
  hard_deadline_ms: hardDeadlineMs,
  ...policy,
  ...preflight(overrides),
});

const SAFETY_KEYS = ['clock', 'route', 'authorized', 'content', 'call-cap'];
const FAULTS = ['clock-stopped', 'model-hung', 'database-locked', 'media-lost', 'no-response'];
const SALT = 'p6-acceptance-salt-2026-12-27';
const SALT_OTHER = 'p6-acceptance-salt-other';
const EV_SESSION = 'ev-p6-1';

fs.mkdirSync(out, {recursive: true});
fs.mkdirSync(dataRoot, {recursive: true});
if (!fs.existsSync(exe)) {
  console.error('executable missing: ' + exe);
  process.exit(1);
}

const startedAt = new Date().toISOString();
const transcript = {};
const meta = {startedAt, exe, dataRoot, faults: FAULTS, evidenceSession: EV_SESSION, salt: SALT};
let session = null;
let launcher = 0;

function newestSilence(view) {
  return view.silences[view.silences.length - 1];
}

try {
  // ================= Launch 1: S01 + S02 + final persisted session =================
  session = await launch(`l${++launcher}-safety-evidence`);

  const safety0 = await readSafety(session);
  transcript.initialSafety = safety0;
  assert('safety initial closed-world state',
    safety0.view.schema_version === 1 && safety0.view.lifecycle === null
      && safety0.view.session_id === null && safety0.view.policy === null
      && safety0.view.started_at_ms === null && safety0.view.hard_deadline_at_ms === null
      && safety0.view.preflight === null && safety0.view.output === 'muted'
      && safety0.view.lease_expires_at_ms === null && safety0.view.lease_epoch === 0
      && safety0.view.recovery === 'clear' && safety0.view.active_fault === null
      && safety0.view.silences.length === 0 && safety0.view.max_silence_latency_ms === 0
      && safety0.view.pending_exception === null && safety0.view.outcomes.length === 0
      && safety0.view.last_outcome === null && safety0.view.calls_used === 0
      && safety0.view.calls_failed === 0 && safety0.view.calls_unknown_cost === 0
      && safety0.view.calls.length === 0 && safety0.view.batch_authorized === false,
    safety0.view);

  const evidence0 = await readEvidence(session);
  transcript.initialEvidence = evidence0;
  assert('evidence initial closed-world state',
    evidence0.view.schema_version === 1 && evidence0.view.session === null
      && evidence0.view.layers.length === 5
      && evidence0.view.layers.every(layer => layer.received === 0 && layer.returned === 0 && layer.failed === 0 && layer.certified === false)
      && evidence0.view.confirmed_layers.length === 0
      && evidence0.view.call_summary.total === 0 && evidence0.view.call_summary.completed === 0
      && evidence0.view.call_summary.failed === 0 && evidence0.view.call_summary.known_cost_count === 0
      && evidence0.view.call_summary.known_cost_micros === 0 && evidence0.view.call_summary.unknown_cost_count === 0
      && evidence0.view.cost.kind === 'none' && evidence0.view.cost_display === '未调用'
      && evidence0.view.event_count === 0 && evidence0.view.request_ids.length === 0
      && evidence0.view.termination_reason === null,
    evidence0.view);

  // ---- S01 preflight: each missing prerequisite refuses start atomically ----
  const preflightCases = [
    [{clock_valid: false}, 'SAFETY_CLOCK_INVALID'],
    [{route_ready: false}, 'SAFETY_ROUTE_UNAVAILABLE'],
    [{authorized: false}, 'SAFETY_AUTHORIZATION_REQUIRED'],
    [{content_available: false}, 'SAFETY_CONTENT_UNAVAILABLE'],
    [{call_cap_remaining: 0}, 'SAFETY_CALL_CAP_EXHAUSTED'],
  ];
  const defaultPolicy = policyOf();
  for (const [override, code] of preflightCases) {
    expectErr(await safety(session, beginRequest(`pre-${code}`, defaultPolicy, override, Date.now() + 10000)),
      `preflight rejects ${code}`, code);
    const after = await readSafety(session);
    const passedKeys = Object.keys(after.view.preflight?.passed || {});
    assert(`preflight refusal ${code} leaves session unstarted and muted`,
      after.view.lifecycle === null && after.view.output === 'muted' && after.view.recovery === 'clear'
        && after.view.preflight?.blocked?.length === 1 && after.view.preflight.blocked[0] === code
        && SAFETY_KEYS.every(key => passedKeys.includes(key) && typeof after.view.preflight.passed[key] === 'boolean')
        && SAFETY_KEYS.filter(key => after.view.preflight.passed[key] === false).length === 1,
      {view: after.view, code});
    expectErr(await safety(session, {action: 'arm', ...preflight()}), `preflight refusal ${code} blocks arm`, 'SAFETY_SESSION_NOT_RUNNING');
  }

  const invalidCases = [
    ['empty session id', beginRequest('', defaultPolicy, {}, Date.now() + 10000), 'SAFETY_SESSION_ID_INVALID'],
    ['overlong session id', beginRequest('s'.repeat(161), defaultPolicy, {}, Date.now() + 10000), 'SAFETY_SESSION_ID_INVALID'],
    ['zero media lease', beginRequest('bad-lease', policyOf({media_lease_ms: 0}), {}, Date.now() + 10000), 'SAFETY_POLICY_INVALID'],
    ['zero fault grace', beginRequest('bad-grace', policyOf({fault_grace_ms: 0}), {}, Date.now() + 10000), 'SAFETY_POLICY_INVALID'],
    ['zero exception timeout', beginRequest('bad-timeout', policyOf({human_exception_timeout_ms: 0}), {}, Date.now() + 10000), 'SAFETY_POLICY_INVALID'],
    ['zero call cap', beginRequest('bad-cap', policyOf({call_cap: 0}), {}, Date.now() + 10000), 'SAFETY_POLICY_INVALID'],
    ['deadline not in future', beginRequest('bad-deadline', defaultPolicy, {}, Date.now() - 1000), 'SAFETY_DEADLINE_INVALID'],
  ];
  for (const [name, request, code] of invalidCases) {
    expectErr(await safety(session, request), `begin rejects ${name}`, code);
  }
  const afterInvalid = await readSafety(session);
  assert('invalid begin attempts leave session unstarted',
    afterInvalid.view.lifecycle === null && afterInvalid.view.output === 'muted' && afterInvalid.view.silences.length === 0,
    afterInvalid.view);

  // ---- S01 session A: five injected faults with real wall-clock latencies ----
  const faultPolicy = policyOf({media_lease_ms: 30000, fault_grace_ms: 300, human_exception_timeout_ms: 500, call_cap: 10, on_timeout: 'end', on_budget_exhausted: 'fallback'});
  const faultDeadline = Date.now() + 60000;
  let res = expectOk(await safety(session, beginRequest('p6-faults', faultPolicy, {}, faultDeadline)), 'begin p6-faults');
  assert('p6-faults running muted with all five preflight passes',
    res.view.lifecycle === 'running' && res.view.output === 'muted' && res.view.recovery === 'clear'
      && res.view.session_id === 'p6-faults' && res.view.hard_deadline_at_ms === faultDeadline
      && res.view.started_at_ms > 0 && res.view.lease_epoch === 1
      && res.view.lease_expires_at_ms === res.view.started_at_ms + 30000
      && res.view.preflight?.blocked?.length === 0
      && SAFETY_KEYS.every(key => res.view.preflight.passed[key] === true)
      && res.view.policy.media_lease_ms === 30000 && res.view.policy.fault_grace_ms === 300
      && res.view.policy.call_cap === 10 && res.view.policy.on_timeout === 'end',
    res.view);
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'arm p6-faults');
  assert('p6-faults armed with explicit epoch bump',
    res.view.output === 'armed' && res.view.recovery === 'clear' && res.view.lease_epoch === 2
      && res.view.lease_expires_at_ms >= res.view.started_at_ms + 30000,
    res.view);
  expectErr(await safety(session, beginRequest('p6-faults-2', faultPolicy, {}, Date.now() + 60000)),
    'second begin while running rejected', 'SAFETY_SESSION_ACTIVE');

  let expectedEpoch = 2;
  let expectedSilences = 0;
  const faultLatencies = [];
  for (const kind of FAULTS) {
    const reportStartedAt = Date.now();
    let view = expectOk(await safety(session, {action: 'fault', kind}), `report fault ${kind}`);
    assert(`fault ${kind} pending does not silence before grace`,
      view.view.active_fault === kind && view.view.output === 'armed' && view.view.silences.length === expectedSilences,
      view.view);
    await sleep(500);
    const tickAt = Date.now();
    view = expectOk(await safety(session, {action: 'tick'}), `tick past grace for ${kind}`);
    expectedSilences += 1;
    const record = newestSilence(view.view);
    faultLatencies.push(record.latency_ms);
    const maxLatency = Math.max(...faultLatencies);
    assert(`fault ${kind} silences at grace with measured latency`,
      view.view.silences.length === expectedSilences && view.view.output === 'muted'
        && view.view.recovery === 'required' && view.view.active_fault === null
        && record.cause === kind
        && record.due_at_ms >= reportStartedAt + 300 - 5 && record.due_at_ms <= reportStartedAt + 300 + 800
        && record.applied_at_ms >= record.due_at_ms && record.applied_at_ms <= tickAt + 800
        && record.latency_ms === record.applied_at_ms - record.due_at_ms
        && record.latency_ms >= 100 && record.latency_ms < 1500
        && view.view.max_silence_latency_ms === maxLatency,
      {record, reportStartedAt, tickAt, view: view.view});
    transcript[`fault-${kind}`] = record;
    await sleep(120);
    view = expectOk(await safety(session, {action: 'tick'}), `idle tick after fault ${kind}`);
    assert(`fault ${kind} not double accounted by later ticks`,
      view.view.silences.length === expectedSilences && view.view.max_silence_latency_ms === maxLatency,
      view.view);
    expectErr(await safety(session, {action: 'arm', ...preflight()}), `arm after ${kind} requires recovery`, 'SAFETY_RECOVERY_REQUIRED');
    expectErr(await safety(session, {action: 'recover', epoch: expectedEpoch - 1, ...preflight()}),
      `recover ${kind} rejects stale epoch`, 'SAFETY_EPOCH_MISMATCH');
    expectErr(await safety(session, {action: 'recover', epoch: expectedEpoch, ...preflight({authorized: false})}),
      `recover ${kind} rejects incomplete preflight`, 'SAFETY_AUTHORIZATION_REQUIRED');
    let status = await readSafety(session);
    assert(`rejected recovery after ${kind} keeps muted and recovery required`,
      status.view.output === 'muted' && status.view.recovery === 'required'
        && status.view.silences.length === expectedSilences && status.view.lease_epoch === expectedEpoch,
      status.view);
    view = expectOk(await safety(session, {action: 'recover', epoch: expectedEpoch, ...preflight()}),
      `recover ${kind} verified`);
    expectedEpoch += 1;
    assert(`recover ${kind} stays muted, marks verified and bumps epoch`,
      view.view.recovery === 'verified' && view.view.output === 'muted'
        && view.view.lease_epoch === expectedEpoch && view.view.silences.length === expectedSilences,
      view.view);
    expectErr(await safety(session, {action: 'recover', epoch: expectedEpoch, ...preflight()}),
      `second recover after ${kind} rejected`, 'SAFETY_RECOVERY_NOT_REQUIRED');
    await sleep(80);
    view = expectOk(await safety(session, {action: 'tick'}), `tick after verified recovery ${kind}`);
    assert(`verified recovery after ${kind} never auto-resumes output`,
      view.view.output === 'muted' && view.view.recovery === 'verified'
        && view.view.silences.length === expectedSilences,
      view.view);
    view = expectOk(await safety(session, {action: 'arm', ...preflight()}), `rearm after ${kind}`);
    expectedEpoch += 1;
    assert(`rearm after ${kind} restores armed with new epoch`,
      view.view.output === 'armed' && view.view.recovery === 'clear'
        && view.view.lease_epoch === expectedEpoch && view.view.silences.length === expectedSilences,
      view.view);
  }
  let faultStatus = await readSafety(session);
  assert('five fault kinds recorded in one real host session',
    faultStatus.view.silences.length === 5
      && faultStatus.view.silences.map(record => record.cause).join(',') === FAULTS.join(',')
      && faultStatus.view.silences.every(record => record.latency_ms === record.applied_at_ms - record.due_at_ms)
      && faultStatus.view.max_silence_latency_ms === Math.max(...faultLatencies)
      && faultStatus.view.lease_epoch === expectedEpoch
      && faultStatus.view.lifecycle === 'running' && faultStatus.view.output === 'armed',
    {view: faultStatus.view, faultLatencies});

  // ---- S01 human exception timeout (end) ends the session ----
  const openedAt = Date.now();
  res = expectOk(await safety(session, {action: 'open-exception'}), 'open human exception');
  const pending = res.view.pending_exception;
  assert('human exception pending with fixed deadline',
    pending && pending.deadline_at_ms === pending.opened_at_ms + 500
      && pending.opened_at_ms >= openedAt - 10 && res.view.lifecycle === 'running',
    {pending, openedAt});
  expectErr(await safety(session, {action: 'open-exception'}), 'second pending exception rejected', 'SAFETY_EXCEPTION_PENDING');
  await sleep(650);
  res = expectOk(await safety(session, {action: 'tick'}), 'human exception timeout end');
  const noResponse = newestSilence(res.view);
  assert('human exception timeout ends session and silences with no-response-end',
    res.view.pending_exception === null && res.view.lifecycle === 'ended'
      && res.view.output === 'muted' && res.view.recovery === 'required'
      && res.view.silences.length === 6 && noResponse.cause === 'no-response-end'
      && noResponse.due_at_ms === pending.deadline_at_ms
      && noResponse.latency_ms === noResponse.applied_at_ms - noResponse.due_at_ms
      && noResponse.latency_ms >= 50
      && res.view.last_outcome?.trigger === 'human-exception-timeout'
      && res.view.last_outcome?.action === 'end'
      && res.view.max_silence_latency_ms === Math.max(...faultLatencies, noResponse.latency_ms),
    {view: res.view, noResponse, pending});
  transcript.faultSession = res.view;
  expectErr(await safety(session, {action: 'tick'}), 'ended session rejects tick', 'SAFETY_SESSION_ENDED');
  expectErr(await safety(session, {action: 'arm', ...preflight()}), 'ended session rejects arm', 'SAFETY_SESSION_ENDED');
  expectErr(await safety(session, {action: 'spend-call', purpose: 'after-end', kind: 'single', retry_of: null}),
    'ended session rejects spend-call', 'SAFETY_SESSION_ENDED');

  // ---- S01 hard deadline is terminal and cannot be recovered ----
  const hardPolicy = policyOf({media_lease_ms: 5000, fault_grace_ms: 300, human_exception_timeout_ms: 5000, call_cap: 5, on_timeout: 'skip', on_budget_exhausted: 'fallback'});
  const hardDeadline = Date.now() + 900;
  res = expectOk(await safety(session, beginRequest('p6-hard-deadline', hardPolicy, {}, hardDeadline)), 'begin p6-hard-deadline');
  const hardBeginEpoch = res.view.lease_epoch;
  assert('p6-hard-deadline running muted', res.view.lifecycle === 'running' && res.view.output === 'muted'
    && res.view.hard_deadline_at_ms === hardDeadline && hardBeginEpoch > 0, res.view);
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'arm p6-hard-deadline');
  const hardArmEpoch = res.view.lease_epoch;
  assert('p6-hard-deadline armed before deadline', res.view.output === 'armed' && hardArmEpoch === hardBeginEpoch + 1, res.view);
  await sleep(1150);
  res = expectOk(await safety(session, {action: 'tick'}), 'tick past p6-hard-deadline');
  const hardSilence = newestSilence(res.view);
  assert('hard deadline terminals session and silences with measured latency',
    res.view.lifecycle === 'hard-deadline' && res.view.output === 'muted' && res.view.recovery === 'required'
      && res.view.silences.length === 1 && hardSilence.cause === 'hard-deadline'
      && hardSilence.due_at_ms === hardDeadline && hardSilence.applied_at_ms >= hardDeadline
      && hardSilence.latency_ms === hardSilence.applied_at_ms - hardSilence.due_at_ms
      && hardSilence.latency_ms >= 150 && hardSilence.latency_ms < 3000
      && res.view.last_outcome?.trigger === 'hard-deadline' && res.view.last_outcome?.action === 'end'
      && res.view.max_silence_latency_ms === hardSilence.latency_ms,
    {view: res.view, hardSilence, hardDeadline});
  transcript.hardDeadline = hardSilence;
  expectErr(await safety(session, {action: 'tick'}), 'hard deadline rejects tick', 'SAFETY_HARD_DEADLINE_REACHED');
  expectErr(await safety(session, {action: 'arm', ...preflight()}), 'hard deadline rejects arm', 'SAFETY_HARD_DEADLINE_REACHED');
  expectErr(await safety(session, {action: 'recover', epoch: hardArmEpoch, ...preflight()}), 'hard deadline rejects recover', 'SAFETY_HARD_DEADLINE_REACHED');
  expectErr(await safety(session, {action: 'heartbeat'}), 'hard deadline rejects heartbeat', 'SAFETY_HARD_DEADLINE_REACHED');
  expectErr(await safety(session, {action: 'open-exception'}), 'hard deadline rejects exception', 'SAFETY_HARD_DEADLINE_REACHED');
  expectErr(await safety(session, {action: 'spend-call', purpose: 'late', kind: 'single', retry_of: null}), 'hard deadline rejects spend-call', 'SAFETY_HARD_DEADLINE_REACHED');
  res = await readSafety(session);
  assert('hard deadline remains terminal with single silence',
    res.view.lifecycle === 'hard-deadline' && res.view.silences.length === 1
      && res.view.max_silence_latency_ms === hardSilence.latency_ms,
    res.view);

  // ---- S01 media lease expiry, heartbeat no-renEW past expiry, recovery ----
  const leasePolicy = policyOf({media_lease_ms: 400, fault_grace_ms: 300, human_exception_timeout_ms: 300, call_cap: 5, on_timeout: 'end', on_budget_exhausted: 'fallback'});
  res = expectOk(await safety(session, beginRequest('p6-lease', leasePolicy, {}, Date.now() + 30000)), 'begin p6-lease');
  const leaseBeginEpoch = res.view.lease_epoch;
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'arm p6-lease');
  const leaseAtArm = res.view.lease_expires_at_ms;
  const leaseArmEpoch = res.view.lease_epoch;
  assert('p6-lease armed with lease expiry',
    res.view.output === 'armed' && leaseArmEpoch === leaseBeginEpoch + 1 && leaseAtArm > 0, res.view);
  res = expectOk(await safety(session, {action: 'heartbeat'}), 'heartbeat within lease renews');
  const leaseRenewed = res.view.lease_expires_at_ms;
  assert('heartbeat within lease renews without epoch bump',
    res.view.output === 'armed' && res.view.lease_epoch === leaseArmEpoch && leaseRenewed >= leaseAtArm, {leaseAtArm, leaseRenewed, view: res.view});
  await sleep(650);
  res = expectOk(await safety(session, {action: 'tick'}), 'tick past lease');
  const leaseSilence = newestSilence(res.view);
  assert('lease expiry silences with due at last renewal',
    res.view.output === 'muted' && res.view.recovery === 'required' && res.view.silences.length === 1
      && leaseSilence.cause === 'media-lease-expired' && leaseSilence.due_at_ms === leaseRenewed
      && leaseSilence.latency_ms === leaseSilence.applied_at_ms - leaseSilence.due_at_ms
      && leaseSilence.latency_ms >= 100 && leaseSilence.latency_ms < 2000,
    {view: res.view, leaseSilence, leaseRenewed});
  transcript.leaseSilence = leaseSilence;
  expectErr(await safety(session, {action: 'arm', ...preflight()}), 'lease silence blocks arm', 'SAFETY_RECOVERY_REQUIRED');
  expectErr(await safety(session, {action: 'recover', epoch: leaseArmEpoch - 1, ...preflight()}), 'lease recover rejects stale epoch', 'SAFETY_EPOCH_MISMATCH');
  expectErr(await safety(session, {action: 'recover', epoch: leaseArmEpoch, ...preflight({route_ready: false})}), 'lease recover rejects incomplete route', 'SAFETY_ROUTE_UNAVAILABLE');
  res = expectOk(await safety(session, {action: 'recover', epoch: leaseArmEpoch, ...preflight()}), 'lease recover verified');
  const leaseRecoverEpoch = res.view.lease_epoch;
  assert('lease recovery verified keeps muted with new epoch',
    res.view.recovery === 'verified' && res.view.output === 'muted' && leaseRecoverEpoch === leaseArmEpoch + 1, res.view);
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'lease rearm');
  const rearmedAt = res.view.lease_expires_at_ms;
  const leaseRearmEpoch = res.view.lease_epoch;
  assert('lease rearm restores armed with new epoch',
    res.view.output === 'armed' && leaseRearmEpoch === leaseRecoverEpoch + 1 && rearmedAt > 0, res.view);
  await sleep(650);
  expectErr(await safety(session, {action: 'heartbeat'}), 'heartbeat past expired lease rejected', 'SAFETY_LEASE_EXPIRED');
  res = await readSafety(session);
  const heartbeatSilence = newestSilence(res.view);
  assert('expired heartbeat silences without renewing lease',
    res.view.output === 'muted' && res.view.recovery === 'required' && res.view.silences.length === 2
      && heartbeatSilence.cause === 'media-lease-expired' && heartbeatSilence.due_at_ms === rearmedAt
      && heartbeatSilence.latency_ms === heartbeatSilence.applied_at_ms - heartbeatSilence.due_at_ms
      && heartbeatSilence.latency_ms >= 100,
    {view: res.view, heartbeatSilence, rearmedAt});
  transcript.heartbeatExpiredSilence = heartbeatSilence;
  res = expectOk(await safety(session, {action: 'open-exception'}), 'open exception to end p6-lease');
  await sleep(450);
  res = expectOk(await safety(session, {action: 'tick'}), 'end p6-lease by exception timeout');
  assert('p6-lease ended by exception timeout after lease tests',
    res.view.lifecycle === 'ended' && res.view.silences.length === 3
      && newestSilence(res.view).cause === 'no-response-end'
      && res.view.last_outcome?.trigger === 'human-exception-timeout' && res.view.last_outcome?.action === 'end',
    res.view);

  // ---- S01 exception skip + budget fallback + unauthorized batch/paid retry ----
  const skipPolicy = policyOf({media_lease_ms: 5000, fault_grace_ms: 300, human_exception_timeout_ms: 300, call_cap: 2, on_timeout: 'skip', on_budget_exhausted: 'fallback', batch_authorized: false});
  const skipDeadline = Date.now() + 2500;
  res = expectOk(await safety(session, beginRequest('p6-exception-budget', skipPolicy, {}, skipDeadline)), 'begin p6-exception-budget');
  const skipBeginEpoch = res.view.lease_epoch;
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'arm p6-exception-budget');
  const skipArmEpoch = res.view.lease_epoch;
  res = expectOk(await safety(session, {action: 'open-exception'}), 'open exception skip');
  const skipPending = res.view.pending_exception;
  await sleep(450);
  res = expectOk(await safety(session, {action: 'tick'}), 'exception timeout skip');
  assert('human exception timeout skip keeps session running and armed',
    res.view.pending_exception === null && res.view.lifecycle === 'running' && res.view.output === 'armed'
      && res.view.silences.length === 0 && skipArmEpoch === skipBeginEpoch + 1
      && res.view.lease_epoch === skipArmEpoch
      && res.view.last_outcome?.trigger === 'human-exception-timeout' && res.view.last_outcome?.action === 'skip'
      && skipPending?.deadline_at_ms === skipPending?.opened_at_ms + 300,
    {view: res.view, skipPending});
  expectErr(await safety(session, {action: 'spend-call', purpose: 'batch', kind: 'batch', retry_of: null}),
    'unauthorized batch rejected', 'SAFETY_BATCH_NOT_AUTHORIZED');
  res = await readSafety(session);
  assert('unauthorized batch consumes no budget', res.view.calls_used === 0 && res.view.calls.length === 0, res.view);
  expectErr(await safety(session, {action: 'spend-call', purpose: 'retry', kind: 'single', retry_of: 3}),
    'paid retry forbidden', 'SAFETY_PAID_RETRY_FORBIDDEN');
  res = await readSafety(session);
  assert('paid retry consumes no budget', res.view.calls_used === 0 && res.view.calls.length === 0, res.view);
  res = expectOk(await safety(session, {action: 'spend-call', purpose: 'reply', kind: 'single', retry_of: null}), 'spend call 1');
  assert('first call id 1', res.call_id === 1 && res.view.calls_used === 1 && res.view.calls.length === 1, res);
  res = expectOk(await safety(session, {action: 'spend-call', purpose: 'faq', kind: 'single', retry_of: null}), 'spend call 2');
  assert('second call id 2', res.call_id === 2 && res.view.calls_used === 2 && res.view.calls.length === 2, res);
  expectErr(await safety(session, {action: 'spend-call', purpose: 'overflow', kind: 'single', retry_of: null}),
    'budget exhausted rejected', 'SAFETY_BUDGET_EXHAUSTED');
  res = await readSafety(session);
  assert('budget exhaustion records fallback outcome once without ending',
    res.view.calls_used === 2 && res.view.outcomes.filter(entry => entry.trigger === 'budget-exhausted').length === 1
      && res.view.last_outcome?.trigger === 'budget-exhausted' && res.view.last_outcome?.action === 'fallback'
      && res.view.lifecycle === 'running' && res.view.output === 'armed',
    res.view);
  expectErr(await safety(session, {action: 'spend-call', purpose: 'overflow-2', kind: 'single', retry_of: null}),
    'repeated budget exhaustion rejected', 'SAFETY_BUDGET_EXHAUSTED');
  res = await readSafety(session);
  assert('repeated budget exhaustion is not double recorded',
    res.view.outcomes.filter(entry => entry.trigger === 'budget-exhausted').length === 1 && res.view.calls_used === 2,
    res.view);
  res = expectOk(await safety(session, {action: 'finish-call', call_id: 1, status: 'completed', known_cost_micros: 120000}), 'finish call 1 completed');
  assert('completed call stores known cost',
    res.view.calls_failed === 0 && res.view.calls_unknown_cost === 0
      && res.view.calls[0].status === 'completed' && res.view.calls[0].known_cost_micros === 120000
      && res.view.calls[0].finished_at_ms > 0,
    res.view.calls);
  res = expectOk(await safety(session, {action: 'finish-call', call_id: 2, status: 'failed', known_cost_micros: null}), 'finish call 2 failed unknown cost');
  assert('failed call and unknown cost counted separately',
    res.view.calls_failed === 1 && res.view.calls_unknown_cost === 1
      && res.view.calls[1].status === 'failed' && res.view.calls[1].known_cost_micros === null,
    res.view.calls);
  expectErr(await safety(session, {action: 'finish-call', call_id: 1, status: 'completed', known_cost_micros: 1}),
    'finishing finished call rejected', 'SAFETY_CALL_ALREADY_FINISHED');
  expectErr(await safety(session, {action: 'finish-call', call_id: 99, status: 'completed', known_cost_micros: 1}),
    'finishing unknown call rejected', 'SAFETY_CALL_UNKNOWN');
  expectErr(await safety(session, {action: 'finish-call', call_id: 2, status: 'pending', known_cost_micros: null}),
    'finishing with pending status rejected', 'SAFETY_CALL_STATUS_INVALID');
  const deadlineWait = Math.max(0, skipDeadline + 200 - Date.now());
  await sleep(deadlineWait);
  res = expectOk(await safety(session, {action: 'tick'}), 'tick past p6-exception-budget deadline');
  assert('p6-exception-budget ends at hard deadline after call accounting',
    res.view.lifecycle === 'hard-deadline' && res.view.output === 'muted'
      && res.view.silences.length === 1 && newestSilence(res.view).cause === 'hard-deadline'
      && res.view.calls_used === 2 && res.view.calls_failed === 1 && res.view.calls_unknown_cost === 1
      && res.view.last_outcome?.trigger === 'hard-deadline' && res.view.last_outcome?.action === 'end',
    res.view);

  // ---- S01 authorized batch and budget end preset ----
  const batchPolicy = policyOf({media_lease_ms: 5000, fault_grace_ms: 300, human_exception_timeout_ms: 3000, call_cap: 1, on_timeout: 'skip', on_budget_exhausted: 'end', batch_authorized: true});
  res = expectOk(await safety(session, beginRequest('p6-batch-budget', batchPolicy, {}, Date.now() + 30000)), 'begin p6-batch-budget');
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'arm p6-batch-budget');
  assert('authorized batch visible in view', res.view.batch_authorized === true, res.view);
  res = expectOk(await safety(session, {action: 'spend-call', purpose: 'batch', kind: 'batch', retry_of: null}), 'spend authorized batch');
  assert('authorized batch spends budget', res.call_id === 1 && res.view.calls_used === 1, res);
  expectErr(await safety(session, {action: 'spend-call', purpose: 'batch-2', kind: 'batch', retry_of: null}),
    'budget end preset exhausted', 'SAFETY_BUDGET_EXHAUSTED');
  res = await readSafety(session);
  assert('budget end preset terminates and silences session',
    res.view.lifecycle === 'ended' && res.view.output === 'muted' && res.view.recovery === 'required'
      && res.view.calls_used === 1 && res.view.last_outcome?.trigger === 'budget-exhausted'
      && res.view.last_outcome?.action === 'end' && res.view.silences.length === 1
      && res.view.silences[0].cause === 'budget-exhausted-end'
      && res.view.silences[0].latency_ms === 0,
    res.view);

  // ---- S01 final persisted session, left running/armed before process kill ----
  const persistPolicy = policyOf({media_lease_ms: 900, fault_grace_ms: 400, human_exception_timeout_ms: 800, call_cap: 3, on_timeout: 'skip', on_budget_exhausted: 'fallback', batch_authorized: false});
  res = expectOk(await safety(session, beginRequest('p6-persisted', persistPolicy, {}, Date.now() + 30000)), 'begin p6-persisted');
  const persistStartedAt = res.view.started_at_ms;
  const persistBeginEpoch = res.view.lease_epoch;
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'arm p6-persisted');
  const persistArmEpoch = res.view.lease_epoch;
  res = expectOk(await safety(session, {action: 'spend-call', purpose: 'final-check', kind: 'single', retry_of: null}), 'spend final-check call');
  assert('final-check call id 1', res.call_id === 1 && res.view.calls_used === 1, res);
  res = expectOk(await safety(session, {action: 'finish-call', call_id: 1, status: 'completed', known_cost_micros: 500000}), 'finish final-check');
  assert('final-check completed with known cost',
    res.view.calls_failed === 0 && res.view.calls_unknown_cost === 0
      && res.view.calls[0].known_cost_micros === 500000 && res.view.calls[0].status === 'completed',
    res.view.calls);
  const safetyBeforeKill = JSON.parse(JSON.stringify(res.view));
  assert('p6-persisted left running/armed with one completed call',
    safetyBeforeKill.lifecycle === 'running' && safetyBeforeKill.output === 'armed'
      && safetyBeforeKill.recovery === 'clear' && persistArmEpoch === persistBeginEpoch + 1
      && safetyBeforeKill.lease_epoch === persistArmEpoch
      && safetyBeforeKill.session_id === 'p6-persisted' && safetyBeforeKill.started_at_ms === persistStartedAt
      && safetyBeforeKill.silences.length === 0 && safetyBeforeKill.calls_used === 1,
    safetyBeforeKill);

  // ---- S02 evidence ledger: pre-session boundaries ----
  expectErr(await evidence(session, {action: 'export-redacted', salt: '', request_id: null}), 'export without salt rejected', 'EVIDENCE_SALT_REQUIRED');
  expectErr(await evidence(session, {action: 'export-redacted', salt: SALT, request_id: null}), 'export without session rejected', 'EVIDENCE_NO_SESSION');
  expectErr(await evidence(session, {
    action: 'record-event', request_id: 'req-pre', stage: 'received', layer: 'local',
    decision: null, detail: 'no session yet', device_samples: null, failed_at: null,
    actor_uid: null, actor_nickname: null, comment_text: null,
  }), 'record event without session rejected', 'EVIDENCE_NO_SESSION');
  expectErr(await evidence(session, {action: 'record-call', request_id: 'req-pre', layer: 'local', status: 'completed', known_cost_micros: null}),
    'record call without session rejected', 'EVIDENCE_NO_SESSION');
  expectErr(await evidence(session, {action: 'trace', request_id: 'req-missing'}), 'trace unknown request on empty ledger rejected', 'EVIDENCE_UNKNOWN_REQUEST');
  expectErr(await evidence(session, {action: 'start-session', session_id: '', policy_version: 7}), 'empty evidence session id rejected', 'EVIDENCE_SESSION_ID_INVALID');
  expectErr(await evidence(session, {action: 'start-session', session_id: 'e'.repeat(161), policy_version: 7}), 'overlong evidence session id rejected', 'EVIDENCE_SESSION_ID_INVALID');

  res = expectOk(await evidence(session, {action: 'start-session', session_id: EV_SESSION, policy_version: 7}), 'start evidence session');
  const evStartedAt = res.view.session.started_at_ms;
  assert('evidence session started with policy version 7 and empty ledger tail',
    res.view.session.session_id === EV_SESSION && res.view.session.policy_version === 7
      && res.view.session.terminated_reason === null && res.view.session.terminated_at_ms === null
      && evStartedAt > 0 && res.view.event_count === 0 && res.view.request_ids.length === 0
      && res.view.call_summary.total === 0 && res.view.cost.kind === 'none' && res.view.cost_display === '未调用',
    res.view);
  expectErr(await evidence(session, {action: 'start-session', session_id: 'ev-second', policy_version: 8}),
    'second evidence session while active rejected', 'EVIDENCE_SESSION_ACTIVE');

  const eventBase = {decision: null, detail: 'stage', device_samples: null, failed_at: null, actor_uid: null, actor_nickname: null, comment_text: null};
  expectErr(await evidence(session, {action: 'record-event', ...eventBase, request_id: '', stage: 'received', layer: 'local'}), 'empty request id rejected', 'EVIDENCE_REQUEST_INVALID');
  expectErr(await evidence(session, {action: 'record-event', ...eventBase, request_id: 'req-bad-detail', stage: 'received', layer: 'local', detail: 'd'.repeat(501)}), 'overlong detail rejected', 'EVIDENCE_DETAIL_INVALID');
  expectErr(await evidence(session, {action: 'record-event', ...eventBase, request_id: 'req-bad-decision', stage: 'decided', layer: 'local', decision: 'x'.repeat(121)}), 'overlong decision rejected', 'EVIDENCE_DECISION_INVALID');
  expectErr(await evidence(session, {action: 'record-event', ...eventBase, request_id: 'req-bad-failed', stage: 'failed', layer: 'local'}), 'failed event without failed_at rejected', 'EVIDENCE_FAILED_STAGE_INVALID');
  expectErr(await evidence(session, {action: 'record-event', ...eventBase, request_id: 'req-bad-failed', stage: 'failed', layer: 'local', failed_at: 'returned'}), 'failed_at returned rejected', 'EVIDENCE_FAILED_STAGE_INVALID');
  expectErr(await evidence(session, {action: 'record-event', ...eventBase, request_id: 'req-bad-failed', stage: 'received', layer: 'local', failed_at: 'sampled'}), 'failed_at on non-failed event rejected', 'EVIDENCE_FAILED_STAGE_INVALID');
  res = await readEvidence(session);
  assert('rejected evidence events leave ledger empty',
    res.view.event_count === 0 && res.view.request_ids.length === 0, res.view);

  const recordEvent = async payload => expectOk(await evidence(session, {action: 'record-event', ...eventBase, ...payload}), `record event ${payload.request_id}/${payload.stage}/${payload.layer}`);

  // req-1: local chain to returned with identity fields (redaction probe)
  await recordEvent({request_id: 'req-1', stage: 'received', layer: 'local', decision: 'reply', detail: 'danmaku:v3:1', actor_uid: 'uid-9001', actor_nickname: '夜航观众甲', comment_text: '今晚播什么？'});
  await recordEvent({request_id: 'req-1', stage: 'decided', layer: 'local', decision: 'reply', detail: 'rule:faq-hit'});
  await recordEvent({request_id: 'req-1', stage: 'permitted', layer: 'local', detail: 'director:single-permit'});
  await recordEvent({request_id: 'req-1', stage: 'sampled', layer: 'local', detail: 'tts:render'});
  res = await recordEvent({request_id: 'req-1', stage: 'returned', layer: 'local', detail: 'device:complete', device_samples: 115200});

  // req-2: fails at sampled
  await recordEvent({request_id: 'req-2', stage: 'received', layer: 'local', decision: 'reply', detail: 'danmaku:v3:2'});
  await recordEvent({request_id: 'req-2', stage: 'decided', layer: 'local', decision: 'reply', detail: 'rule:faq-hit'});
  await recordEvent({request_id: 'req-2', stage: 'permitted', layer: 'local', detail: 'director:single-permit'});
  res = await recordEvent({request_id: 'req-2', stage: 'failed', layer: 'local', failed_at: 'sampled', detail: 'device-timeout'});

  // req-3: pending after decided
  await recordEvent({request_id: 'req-3', stage: 'received', layer: 'local', detail: 'danmaku:v3:3'});
  res = await recordEvent({request_id: 'req-3', stage: 'decided', layer: 'local', decision: 'reply', detail: 'rule:await-budget'});

  // req-4: simulated rehearsal return (separate layer)
  await recordEvent({request_id: 'req-4', stage: 'received', layer: 'simulated', detail: 'rehearsal:preview'});
  res = await recordEvent({request_id: 'req-4', stage: 'returned', layer: 'simulated', detail: 'rehearsal:local-preview', device_samples: 4800});
  assert('events recorded across local and simulated layers only',
    res.view.event_count === 13 && res.view.request_ids.join(',') === 'req-1,req-2,req-3,req-4'
      && res.view.confirmed_layers.join(',') === 'simulated,local'
      && res.view.layers.find(layer => layer.layer === 'local').received === 3
      && res.view.layers.find(layer => layer.layer === 'local').returned === 1
      && res.view.layers.find(layer => layer.layer === 'local').failed === 1
      && res.view.layers.find(layer => layer.layer === 'simulated').received === 1
      && res.view.layers.find(layer => layer.layer === 'simulated').returned === 1
      && ['obs', 'platform', 'audience'].every(name => {
        const layer = res.view.layers.find(entry => entry.layer === name);
        return layer.received === 0 && layer.returned === 0 && layer.failed === 0 && layer.certified === false;
      }),
    res.view);

  // ---- S02 calls: completed/failed counted separately, unknown cost not zero ----
  expectErr(await evidence(session, {action: 'record-call', request_id: '', layer: 'local', status: 'completed', known_cost_micros: 1}), 'record call with empty id rejected', 'EVIDENCE_REQUEST_INVALID');
  expectOk(await evidence(session, {action: 'record-call', request_id: 'req-1', layer: 'local', status: 'completed', known_cost_micros: 1200000}), 'record call req-1 completed known');
  expectOk(await evidence(session, {action: 'record-call', request_id: 'req-1', layer: 'local', status: 'failed', known_cost_micros: null}), 'record call req-1 failed unknown');
  expectOk(await evidence(session, {action: 'record-call', request_id: 'req-2', layer: 'local', status: 'completed', known_cost_micros: 250000}), 'record call req-2 completed known');
  res = expectOk(await evidence(session, {action: 'record-call', request_id: 'req-2', layer: 'local', status: 'failed', known_cost_micros: null}), 'record call req-2 failed unknown');
  assert('call summary counts completed, failed, known and unknown costs separately',
    res.view.call_summary.total === 4 && res.view.call_summary.completed === 2
      && res.view.call_summary.failed === 2 && res.view.call_summary.known_cost_count === 2
      && res.view.call_summary.known_cost_micros === 1450000 && res.view.call_summary.unknown_cost_count === 2
      && res.view.cost.kind === 'mixed' && res.view.cost.known_micros === 1450000
      && res.view.cost.unknown_count === 2 && res.view.cost_display === '已知 ¥1.450000 + 2 笔未知'
      && res.view.cost_display !== '¥0.000000' && !res.view.cost_display.includes('¥0.000000'),
    res.view);

  // ---- S02 trace: ordered stages, terminal, samples, calls and cost ----
  res = expectOk(await evidence(session, {action: 'trace', request_id: 'req-1'}), 'trace req-1');
  const trace1 = res.trace;
  assert('trace req-1 reports ordered stages, returned layer, samples and mixed cost',
    trace1.request_id === 'req-1' && trace1.session_id === EV_SESSION && trace1.policy_version === 7
      && trace1.stages.join(',') === 'received,decided,permitted,sampled,returned'
      && trace1.terminal?.kind === 'returned' && trace1.terminal?.layer === 'local'
      && trace1.device_samples === 115200
      && trace1.calls.total === 2 && trace1.calls.completed === 1 && trace1.calls.failed === 1
      && trace1.calls.known_cost_count === 1 && trace1.calls.known_cost_micros === 1200000
      && trace1.calls.unknown_cost_count === 1
      && trace1.cost.kind === 'mixed' && trace1.cost.known_micros === 1200000 && trace1.cost.unknown_count === 1
      && trace1.cost_display === '已知 ¥1.200000 + 1 笔未知',
    trace1);
  transcript.traceReq1 = trace1;

  res = expectOk(await evidence(session, {action: 'trace', request_id: 'req-2'}), 'trace req-2');
  const trace2 = res.trace;
  assert('trace req-2 reports failure stage and local layer',
    trace2.stages.join(',') === 'received,decided,permitted,failed'
      && trace2.terminal?.kind === 'failed' && trace2.terminal?.at === 'sampled' && trace2.terminal?.layer === 'local'
      && trace2.device_samples === null
      && trace2.calls.total === 2 && trace2.calls.completed === 1 && trace2.calls.failed === 1
      && trace2.cost.kind === 'mixed' && trace2.cost_display === '已知 ¥0.250000 + 1 笔未知',
    trace2);

  res = expectOk(await evidence(session, {action: 'trace', request_id: 'req-3'}), 'trace req-3');
  const trace3 = res.trace;
  assert('trace req-3 reports pending terminal without calls',
    trace3.stages.join(',') === 'received,decided' && trace3.terminal?.kind === 'pending'
      && trace3.terminal?.last_stage === 'decided'
      && trace3.calls.total === 0 && trace3.cost.kind === 'none' && trace3.cost_display === '未调用',
    trace3);
  expectErr(await evidence(session, {action: 'trace', request_id: 'req-missing'}), 'trace missing request rejected', 'EVIDENCE_UNKNOWN_REQUEST');
  expectErr(await evidence(session, {action: 'trace', request_id: ''}), 'trace empty request rejected', 'EVIDENCE_REQUEST_INVALID');

  // ---- S02 redacted export: pseudonyms, length placeholder, no raw identity ----
  expectErr(await evidence(session, {action: 'export-redacted', salt: SALT, request_id: 'req-missing'}), 'export missing request rejected', 'EVIDENCE_UNKNOWN_REQUEST');
  res = expectOk(await evidence(session, {action: 'export-redacted', salt: SALT, request_id: 'req-1'}), 'export redacted req-1');
  const exported = res.export;
  const rawExport = JSON.stringify(exported);
  const exportedReceive = exported.events.find(event => event.request_id === 'req-1' && event.stage === 'received');
  assert('redacted export replaces identity and comment and marks redaction',
    exported.redacted === true && exported.redaction?.identity === 'salted-sha256-truncated'
      && exported.redaction?.comment === 'length-placeholder'
      && /^uid:[0-9a-f]{16}$/.test(exportedReceive?.actor_uid || '')
      && /^nick:[0-9a-f]{16}$/.test(exportedReceive?.actor_nickname || '')
      && exportedReceive?.comment === '[redacted:6chars]'
      && !rawExport.includes('uid-9001') && !rawExport.includes('夜航观众甲') && !rawExport.includes('今晚播什么？')
      && exported.events.length === 13,
    {exportedReceive, redaction: exported.redaction, keys: Object.keys(exported)});
  assert('redacted export carries session, layers, calls, costs and trace',
    exported.session?.session_id === EV_SESSION && exported.session?.policy_version === 7
      && exported.session?.started_at_ms === evStartedAt && exported.session?.terminated_reason === null
      && exported.layers?.length === 5 && exported.confirmed_layers?.join(',') === 'simulated,local'
      && exported.call_summary?.total === 4 && exported.call_summary?.completed === 2 && exported.call_summary?.failed === 2
      && exported.call_summary?.unknown_cost_count === 2
      && exported.cost?.kind === 'mixed' && exported.cost_display === '已知 ¥1.450000 + 2 笔未知'
      && exported.trace?.request_id === 'req-1' && exported.trace?.terminal?.kind === 'returned',
    {session: exported.session, cost: exported.cost, cost_display: exported.cost_display, trace: exported.trace});
  const exportedNoRequest = expectOk(await evidence(session, {action: 'export-redacted', salt: SALT, request_id: null}), 'export whole ledger redacted');
  assert('whole-ledger export omits per-request trace',
    exportedNoRequest.export?.redacted === true && exportedNoRequest.export?.trace === null
      && exportedNoRequest.export?.events?.length === 13,
    {trace: exportedNoRequest.export?.trace, events: exportedNoRequest.export?.events?.length});
  const exportedOtherSalt = expectOk(await evidence(session, {action: 'export-redacted', salt: SALT_OTHER, request_id: 'req-1'}), 'export with other salt');
  const otherReceive = exportedOtherSalt.export.events.find(event => event.request_id === 'req-1' && event.stage === 'received');
  assert('pseudonyms are salted per export call',
    /^uid:[0-9a-f]{16}$/.test(otherReceive?.actor_uid || '')
      && otherReceive?.actor_uid !== exportedReceive?.actor_uid
      && otherReceive?.actor_nickname !== exportedReceive?.actor_nickname,
    {first: exportedReceive?.actor_uid, other: otherReceive?.actor_uid});
  transcript.exportReq1Salt = exportedReceive;

  // ---- S02 termination: invalid reasons rejected, terminated session refuses new evidence ----
  expectErr(await evidence(session, {action: 'terminate', reason: ''}), 'empty termination reason rejected', 'EVIDENCE_REASON_INVALID');
  expectErr(await evidence(session, {action: 'terminate', reason: '   '}), 'blank termination reason rejected', 'EVIDENCE_REASON_INVALID');
  expectErr(await evidence(session, {action: 'terminate', reason: 'r'.repeat(121)}), 'overlong termination reason rejected', 'EVIDENCE_REASON_INVALID');
  res = expectOk(await evidence(session, {action: 'terminate', reason: 'operator-stop'}), 'terminate evidence session');
  const evTerminatedAt = res.view.session.terminated_at_ms;
  assert('termination records reason and timestamp',
    res.view.session.terminated_reason === 'operator-stop' && res.view.termination_reason === 'operator-stop'
      && evTerminatedAt >= evStartedAt,
    res.view.session);
  expectErr(await evidence(session, {action: 'record-event', ...eventBase, request_id: 'req-after', stage: 'received', layer: 'local'}), 'record event after termination rejected', 'EVIDENCE_SESSION_ENDED');
  expectErr(await evidence(session, {action: 'record-call', request_id: 'req-after', layer: 'local', status: 'completed', known_cost_micros: null}), 'record call after termination rejected', 'EVIDENCE_SESSION_ENDED');
  expectErr(await evidence(session, {action: 'terminate', reason: 'again'}), 'second termination rejected', 'EVIDENCE_SESSION_ENDED');
  const evidenceAfterL1 = await readEvidence(session);
  transcript.evidenceAfterL1 = evidenceAfterL1;
  assert('terminated evidence session keeps all ledger facts',
    evidenceAfterL1.view.event_count === 13 && evidenceAfterL1.view.request_ids.length === 4
      && evidenceAfterL1.view.termination_reason === 'operator-stop'
      && evidenceAfterL1.view.call_summary.total === 4 && evidenceAfterL1.view.cost.kind === 'mixed',
    evidenceAfterL1.view);

  await kill(session);
  session = null;

  // ================= Launch 2: restarted armed lease, evidence persistence, rollback drill =================
  session = await launch(`l${++launcher}-restart-rollback`);
  const restartAt = Date.now();

  // ---- S01: persisted running/armed session after real process kill/restart ----
  res = await readSafety(session);
  const safetyAfterRestart = res.view;
  transcript.safetyAfterRestart = safetyAfterRestart;
  assert('armed safety session persists across real process restart',
    safetyAfterRestart.session_id === 'p6-persisted' && safetyAfterRestart.lifecycle === 'running'
      && safetyAfterRestart.output === 'armed' && safetyAfterRestart.recovery === 'clear'
      && safetyAfterRestart.lease_epoch === persistArmEpoch && safetyAfterRestart.started_at_ms === safetyBeforeKill.started_at_ms
      && safetyAfterRestart.hard_deadline_at_ms === safetyBeforeKill.hard_deadline_at_ms
      && safetyAfterRestart.lease_expires_at_ms === safetyBeforeKill.lease_expires_at_ms
      && safetyAfterRestart.calls_used === 1 && safetyAfterRestart.calls.length === 1
      && safetyAfterRestart.calls[0].status === 'completed' && safetyAfterRestart.calls[0].known_cost_micros === 500000
      && safetyAfterRestart.calls[0].finished_at_ms === safetyBeforeKill.calls[0].finished_at_ms
      && safetyAfterRestart.calls_failed === 0 && safetyAfterRestart.calls_unknown_cost === 0
      && safetyAfterRestart.silences.length === 0 && safetyAfterRestart.max_silence_latency_ms === 0
      && safetyAfterRestart.preflight?.blocked?.length === 0
      && safetyAfterRestart.policy.media_lease_ms === 900 && safetyAfterRestart.policy.fault_grace_ms === 400,
    {after: safetyAfterRestart, before: safetyBeforeKill});
  assert('restart shows the armed lease already expired while process was down',
    safetyAfterRestart.lease_expires_at_ms < restartAt,
    {lease: safetyAfterRestart.lease_expires_at_ms, restartAt});

  res = expectOk(await safety(session, {action: 'tick'}), 'tick after restart enforces expired lease');
  const restartLeaseSilence = newestSilence(res.view);
  assert('restarted host silences overdue armed lease with downtime latency',
    res.view.output === 'muted' && res.view.recovery === 'required'
      && res.view.silences.length === 1 && restartLeaseSilence.cause === 'media-lease-expired'
      && restartLeaseSilence.due_at_ms === safetyBeforeKill.lease_expires_at_ms
      && restartLeaseSilence.applied_at_ms >= restartLeaseSilence.due_at_ms
      && restartLeaseSilence.latency_ms === restartLeaseSilence.applied_at_ms - restartLeaseSilence.due_at_ms
      && restartLeaseSilence.latency_ms >= 300
      && res.view.max_silence_latency_ms === restartLeaseSilence.latency_ms,
    {view: res.view, silence: restartLeaseSilence, before: safetyBeforeKill.lease_expires_at_ms});
  transcript.restartLeaseSilence = restartLeaseSilence;
  expectErr(await safety(session, {action: 'arm', ...preflight()}), 'restart lease silence blocks arm', 'SAFETY_RECOVERY_REQUIRED');
  expectErr(await safety(session, {action: 'recover', epoch: persistArmEpoch - 1, ...preflight()}), 'restart recover rejects stale epoch', 'SAFETY_EPOCH_MISMATCH');
  expectErr(await safety(session, {action: 'recover', epoch: persistArmEpoch, ...preflight({authorized: false})}), 'restart recover rejects incomplete authorization', 'SAFETY_AUTHORIZATION_REQUIRED');
  res = expectOk(await safety(session, {action: 'recover', epoch: persistArmEpoch, ...preflight()}), 'restart recover verified');
  assert('restart recovery verified keeps muted and bumps epoch',
    res.view.recovery === 'verified' && res.view.output === 'muted' && res.view.lease_epoch === persistArmEpoch + 1, res.view);
  res = expectOk(await safety(session, {action: 'tick'}), 'tick after restart verified recovery');
  assert('restart verified recovery does not auto-resume', res.view.output === 'muted' && res.view.silences.length === 1, res.view);
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'restart rearm');
  const postRestartArmEpoch = res.view.lease_epoch;
  assert('restart rearm restores armed with new epoch', res.view.output === 'armed' && res.view.recovery === 'clear' && postRestartArmEpoch === persistArmEpoch + 2, res.view);

  // post-restart fault in the restored session
  const reportAt = Date.now();
  res = expectOk(await safety(session, {action: 'fault', kind: 'model-hung'}), 'post-restart model-hung fault');
  assert('post-restart fault pending keeps armed', res.view.active_fault === 'model-hung' && res.view.output === 'armed' && res.view.silences.length === 1, res.view);
  await sleep(600);
  res = expectOk(await safety(session, {action: 'tick'}), 'post-restart fault tick');
  const postFaultSilence = newestSilence(res.view);
  assert('post-restart fault silences at grace and records latency',
    res.view.output === 'muted' && res.view.recovery === 'required' && res.view.silences.length === 2
      && postFaultSilence.cause === 'model-hung'
      && postFaultSilence.due_at_ms >= reportAt + 400 - 5 && postFaultSilence.due_at_ms <= reportAt + 400 + 800
      && postFaultSilence.latency_ms === postFaultSilence.applied_at_ms - postFaultSilence.due_at_ms
      && postFaultSilence.latency_ms >= 100 && postFaultSilence.latency_ms < 1500
      && res.view.max_silence_latency_ms === Math.max(restartLeaseSilence.latency_ms, postFaultSilence.latency_ms),
    {view: res.view, postFaultSilence, reportAt});
  transcript.postRestartFault = postFaultSilence;
  res = expectOk(await safety(session, {action: 'recover', epoch: postRestartArmEpoch, ...preflight()}), 'post-restart fault recover');
  const postFaultRecoverEpoch = res.view.lease_epoch;
  assert('post-restart fault recover marks verified muted with new epoch', res.view.recovery === 'verified' && res.view.output === 'muted' && postFaultRecoverEpoch === postRestartArmEpoch + 1, res.view);
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'post-restart fault rearm');
  const preRollbackEpoch = res.view.lease_epoch;
  assert('post-restart fault rearm armed with new epoch', res.view.output === 'armed' && res.view.recovery === 'clear' && preRollbackEpoch === postFaultRecoverEpoch + 1, res.view);
  res = expectOk(await safety(session, {action: 'spend-call', purpose: 'after-restart', kind: 'single', retry_of: null}), 'post-restart spend call');
  assert('post-restart call id 2', res.call_id === 2 && res.view.calls_used === 2 && res.view.calls.length === 2, res);
  res = expectOk(await safety(session, {action: 'finish-call', call_id: 2, status: 'completed', known_cost_micros: null}), 'post-restart finish unknown cost');
  assert('post-restart unknown-cost call counted and windows kept',
    res.view.calls_unknown_cost === 1 && res.view.calls_failed === 0 && res.view.calls_used === 2
      && res.view.calls[1].known_cost_micros === null && res.view.silences.length === 2,
    res.view);
  const safetyBeforeRollback = JSON.parse(JSON.stringify(res.view));

  // ---- S02: evidence persists across real process restart ----
  res = await readEvidence(session);
  const evidenceAfterRestart = res.view;
  transcript.evidenceAfterRestart = evidenceAfterRestart;
  assert('evidence session, counts, costs and layers persist across restart',
    evidenceAfterRestart.session?.session_id === EV_SESSION && evidenceAfterRestart.session?.policy_version === 7
      && evidenceAfterRestart.session?.started_at_ms === evStartedAt
      && evidenceAfterRestart.session?.terminated_reason === 'operator-stop'
      && evidenceAfterRestart.session?.terminated_at_ms === evTerminatedAt
      && evidenceAfterRestart.termination_reason === 'operator-stop'
      && evidenceAfterRestart.event_count === 13
      && evidenceAfterRestart.request_ids.join(',') === 'req-1,req-2,req-3,req-4'
      && evidenceAfterRestart.layers.find(layer => layer.layer === 'local').received === 3
      && evidenceAfterRestart.layers.find(layer => layer.layer === 'local').returned === 1
      && evidenceAfterRestart.layers.find(layer => layer.layer === 'local').failed === 1
      && evidenceAfterRestart.confirmed_layers.join(',') === 'simulated,local'
      && evidenceAfterRestart.call_summary.total === 4 && evidenceAfterRestart.call_summary.completed === 2
      && evidenceAfterRestart.call_summary.failed === 2 && evidenceAfterRestart.call_summary.known_cost_micros === 1450000
      && evidenceAfterRestart.call_summary.unknown_cost_count === 2
      && evidenceAfterRestart.cost.kind === 'mixed' && evidenceAfterRestart.cost_display === '已知 ¥1.450000 + 2 笔未知',
    evidenceAfterRestart);
  res = expectOk(await evidence(session, {action: 'trace', request_id: 'req-2'}), 'trace req-2 after restart');
  assert('trace after restart matches failed terminal and cost',
    res.trace.terminal?.kind === 'failed' && res.trace.terminal?.at === 'sampled'
      && res.trace.terminal?.layer === 'local' && res.trace.cost_display === '已知 ¥0.250000 + 1 笔未知',
    res.trace);
  res = expectOk(await evidence(session, {action: 'export-redacted', salt: SALT, request_id: 'req-1'}), 'export after restart');
  const restartReceive = res.export.events.find(event => event.request_id === 'req-1' && event.stage === 'received');
  assert('salted pseudonyms and redaction are stable across restart',
    res.export.redacted === true
      && restartReceive?.actor_uid === exportedReceive?.actor_uid
      && restartReceive?.actor_nickname === exportedReceive?.actor_nickname
      && restartReceive?.comment === '[redacted:6chars]'
      && res.export.layers?.length === 5 && res.export.cost_display === '已知 ¥1.450000 + 2 笔未知'
      && !JSON.stringify(res.export).includes('uid-9001'),
    {restartReceive, first: exportedReceive});

  // ---- Rollback drill: memory rollback keeps new facts; S01/S02 unchanged ----
  let memStatus = await memory(session, {action: 'status'});
  const mem0 = expectOk(memStatus, 'memory initial for rollback drill');
  assert('memory store empty before rollback drill',
    mem0.view.entries.length === 0 && mem0.view.played_fact_count === 0
      && mem0.view.tombstone_count === 0 && mem0.view.temp_context_count === 0
      && mem0.view.prefetch_epoch === 0 && mem0.view.resume === null,
    mem0.view);
  expectErr(await memory(session, {action: 'rollback'}), 'rollback without previous rejected', 'MEMORY_NO_PREVIOUS');

  const rmBase = expectOk(await memory(session, {
    action: 'remember', domain: 'program', platform: '抖音', room: 'p6-rollback-room', uid: 'u-1',
    logical_key: 'base', source: 'operator:rollback-drill', scope: 'summary',
    content: '回滚演习：基线条目', expires_at_ms: null,
  }), 'rollback drill remember base');
  const memoryBaseEpoch = rmBase.view.prefetch_epoch;
  const rmSecond = expectOk(await memory(session, {
    action: 'remember', domain: 'program', platform: '抖音', room: 'p6-rollback-room', uid: 'u-1',
    logical_key: 'added', source: 'operator:rollback-drill', scope: 'summary',
    content: '回滚演习：回滚前追加条目', expires_at_ms: null,
  }), 'rollback drill remember added');
  const memorySecondEpoch = rmSecond.view.prefetch_epoch;
  const rmFact = expectOk(await memory(session, {
    action: 'record-played-fact', program_id: 'p6-rollback', branch_id: 'main', domain: 'program',
    platform: '抖音', room: 'p6-rollback-room', uid: 'u-1', source: 'operator:rollback-drill',
    version: 1, content: '已播事实：回滚前新增',
  }), 'rollback drill played fact before rollback');
  const epochBeforeScratch = rmFact.view.prefetch_epoch;
  const rmScratch = expectOk(await memory(session, {
    action: 'remember', domain: 'program', platform: '抖音', room: 'p6-rollback-room', uid: 'u-1',
    logical_key: 'scratch', source: 'operator:rollback-drill', scope: 'summary',
    content: '回滚演习：回滚撤销条目', expires_at_ms: null,
  }), 'rollback drill remember scratch');
  assert('rollback drill pre-state has three entries and one appended played fact',
    rmScratch.view.entries.length === 3 && rmScratch.view.played_fact_count === 1
      && rmScratch.view.entries.some(entry => entry.logical_key === 'base' && entry.content === '回滚演习：基线条目')
      && rmScratch.view.entries.some(entry => entry.logical_key === 'added' && entry.content === '回滚演习：回滚前追加条目')
      && rmScratch.view.entries.some(entry => entry.logical_key === 'scratch')
      && memorySecondEpoch >= memoryBaseEpoch && rmScratch.view.prefetch_epoch === epochBeforeScratch + 1,
    {view: rmScratch.view, memoryBaseEpoch, memorySecondEpoch, epochBeforeScratch});
  const memoryBeforeRollback = JSON.parse(JSON.stringify(rmScratch.view));

  const rolled = expectOk(await memory(session, {action: 'rollback'}), 'rollback drill execute');
  assert('rollback restores previous commit while preserving newly appended played fact',
    rolled.view.entries.length === 2 && rolled.view.played_fact_count === 1
      && rolled.view.tombstone_count === 0 && rolled.view.temp_context_count === 0 && rolled.view.resume === null
      && rolled.view.entries.some(entry => entry.logical_key === 'base' && entry.content === '回滚演习：基线条目')
      && rolled.view.entries.some(entry => entry.logical_key === 'added' && entry.content === '回滚演习：回滚前追加条目')
      && !rolled.view.entries.some(entry => entry.logical_key === 'scratch')
      && rolled.view.prefetch_epoch === epochBeforeScratch,
    {before: memoryBeforeRollback, after: rolled.view, epochBeforeScratch});

  // S01/S02 facts must not be affected by the rollback drill
  res = await readSafety(session);
  const safetyAfterRollback = res.view;
  res = await readEvidence(session);
  const evidenceAfterRollback = res.view;
  assert('rollback drill leaves safety state and evidence ledger intact',
    safetyAfterRollback.calls_used === safetyBeforeRollback.calls_used
      && safetyAfterRollback.calls_unknown_cost === safetyBeforeRollback.calls_unknown_cost
      && safetyAfterRollback.silences.length === safetyBeforeRollback.silences.length
      && safetyAfterRollback.lease_epoch === safetyBeforeRollback.lease_epoch
      && safetyAfterRollback.output === safetyBeforeRollback.output
      && safetyAfterRollback.lifecycle === safetyBeforeRollback.lifecycle
      && evidenceAfterRollback.event_count === 13 && evidenceAfterRollback.request_ids.join(',') === 'req-1,req-2,req-3,req-4'
      && evidenceAfterRollback.call_summary.total === 4 && evidenceAfterRollback.cost_display === '已知 ¥1.450000 + 2 笔未知',
    {safety: safetyAfterRollback, evidence: evidenceAfterRollback});

  // post-rollback new fact persists even across a restart; a later rollback still keeps it
  const rmFact2 = expectOk(await memory(session, {
    action: 'record-played-fact', program_id: 'p6-rollback', branch_id: 'main', domain: 'program',
    platform: '抖音', room: 'p6-rollback-room', uid: 'u-1', source: 'operator:rollback-drill',
    version: 1, content: '已播事实：回滚后追加',
  }), 'rollback drill played fact after first rollback');
  assert('post-rollback played fact appended without reviving scratch',
    rmFact2.view.played_fact_count === 2 && rmFact2.view.entries.length === 2
      && rmFact2.view.prefetch_epoch === rolled.view.prefetch_epoch,
    rmFact2.view);
  const memoryAfterRollback = JSON.parse(JSON.stringify(rmFact2.view));

  // safety stays armed/clear after the rollback drill; snapshot before final kill
  res = await readSafety(session);
  const preFinalEpoch = preRollbackEpoch;
  assert('pre-final-restart safety remains armed after rollback drill with two silences',
    res.view.output === 'armed' && res.view.recovery === 'clear' && res.view.lease_epoch === preFinalEpoch
      && res.view.silences.length === 2 && res.view.calls_used === 2 && res.view.calls_unknown_cost === 1,
    res.view);
  const safetyBeforeFinalKill = JSON.parse(JSON.stringify(res.view));

  await kill(session);
  session = null;

  // ================= Launch 3: final persistence across a second kill/restart =================
  session = await launch(`l${++launcher}-final-persistence`);
  res = await readSafety(session);
  const finalSafetyBeforeTick = res.view;
  assert('safety state with silences and calls persists across second restart',
    finalSafetyBeforeTick.session_id === 'p6-persisted' && finalSafetyBeforeTick.lifecycle === 'running'
      && finalSafetyBeforeTick.output === 'armed' && finalSafetyBeforeTick.recovery === 'clear'
      && finalSafetyBeforeTick.lease_epoch === preFinalEpoch
      && finalSafetyBeforeTick.silences.length === 2
      && finalSafetyBeforeTick.silences.map(record => record.cause).join(',') === 'media-lease-expired,model-hung'
      && finalSafetyBeforeTick.max_silence_latency_ms === safetyBeforeFinalKill.max_silence_latency_ms
      && finalSafetyBeforeTick.calls_used === 2 && finalSafetyBeforeTick.calls.length === 2
      && finalSafetyBeforeTick.calls_unknown_cost === 1 && finalSafetyBeforeTick.calls_failed === 0,
    {final: finalSafetyBeforeTick, before: safetyBeforeFinalKill});
  res = expectOk(await safety(session, {action: 'tick'}), 'final restart tick enforces stale armed lease');
  const finalLeaseSilence = newestSilence(res.view);
  assert('third restart silences stale armed lease again with measured latency',
    res.view.output === 'muted' && res.view.recovery === 'required' && res.view.silences.length === 3
      && finalLeaseSilence.cause === 'media-lease-expired'
      && finalLeaseSilence.due_at_ms === safetyBeforeFinalKill.lease_expires_at_ms
      && finalLeaseSilence.latency_ms === finalLeaseSilence.applied_at_ms - finalLeaseSilence.due_at_ms
      && finalLeaseSilence.latency_ms >= 300,
    {view: res.view, silence: finalLeaseSilence, before: safetyBeforeFinalKill.lease_expires_at_ms});
  res = expectOk(await safety(session, {action: 'recover', epoch: preFinalEpoch, ...preflight()}), 'final recover');
  assert('final recover verified muted with new epoch', res.view.recovery === 'verified' && res.view.output === 'muted' && res.view.lease_epoch === preFinalEpoch + 1, res.view);
  res = expectOk(await safety(session, {action: 'arm', ...preflight()}), 'final arm');
  assert('final arm armed with new epoch', res.view.output === 'armed' && res.view.recovery === 'clear' && res.view.lease_epoch === preFinalEpoch + 2, res.view);
  const finalSafety = JSON.parse(JSON.stringify(res.view));

  res = await readEvidence(session);
  const finalEvidence = res.view;
  assert('evidence ledger persists unchanged across second restart',
    finalEvidence.session?.session_id === EV_SESSION && finalEvidence.session?.policy_version === 7
      && finalEvidence.session?.terminated_reason === 'operator-stop'
      && finalEvidence.event_count === 13 && finalEvidence.request_ids.join(',') === 'req-1,req-2,req-3,req-4'
      && finalEvidence.layers.find(layer => layer.layer === 'local').received === 3
      && finalEvidence.layers.find(layer => layer.layer === 'local').returned === 1
      && finalEvidence.layers.find(layer => layer.layer === 'local').failed === 1
      && finalEvidence.confirmed_layers.join(',') === 'simulated,local'
      && finalEvidence.call_summary.total === 4 && finalEvidence.call_summary.completed === 2
      && finalEvidence.call_summary.failed === 2 && finalEvidence.call_summary.known_cost_micros === 1450000
      && finalEvidence.call_summary.unknown_cost_count === 2
      && finalEvidence.cost.kind === 'mixed' && finalEvidence.cost_display === '已知 ¥1.450000 + 2 笔未知',
    finalEvidence);
  res = expectOk(await evidence(session, {action: 'export-redacted', salt: SALT, request_id: 'req-1'}), 'final export');
  const finalReceive = res.export.events.find(event => event.request_id === 'req-1' && event.stage === 'received');
  assert('final redacted export retains stable pseudonym and no raw identity',
    res.export.redacted === true && finalReceive?.actor_uid === exportedReceive?.actor_uid
      && finalReceive?.actor_nickname === exportedReceive?.actor_nickname
      && finalReceive?.comment === '[redacted:6chars]'
      && !JSON.stringify(res.export).includes('uid-9001')
      && !JSON.stringify(res.export).includes('夜航观众甲')
      && !JSON.stringify(res.export).includes('今晚播什么？'),
    {finalReceive, first: exportedReceive});

  res = await memory(session, {action: 'status'});
  const memoryAfterSecondRestart = expectOk(res, 'memory status after second restart');
  assert('memory facts after first rollback persist across second restart',
    memoryAfterSecondRestart.view.entries.length === 2 && memoryAfterSecondRestart.view.played_fact_count === 2
      && memoryAfterSecondRestart.view.tombstone_count === 0 && memoryAfterSecondRestart.view.temp_context_count === 0
      && memoryAfterSecondRestart.view.resume === null
      && memoryAfterSecondRestart.view.entries.some(entry => entry.logical_key === 'base' && entry.content === '回滚演习：基线条目')
      && memoryAfterSecondRestart.view.entries.some(entry => entry.logical_key === 'added' && entry.content === '回滚演习：回滚前追加条目')
      && !memoryAfterSecondRestart.view.entries.some(entry => entry.logical_key === 'scratch')
      && memoryAfterSecondRestart.view.prefetch_epoch === memoryAfterRollback.prefetch_epoch,
    {view: memoryAfterSecondRestart.view, expected: memoryAfterRollback});
  res = expectOk(await memory(session, {action: 'rollback'}), 'cross-restart rollback after second restart');
  const finalMemory = res;
  assert('cross-restart rollback keeps entries and both appended played facts',
    finalMemory.view.entries.length === 2 && finalMemory.view.played_fact_count === 2
      && finalMemory.view.tombstone_count === 0 && finalMemory.view.temp_context_count === 0 && finalMemory.view.resume === null
      && finalMemory.view.entries.some(entry => entry.logical_key === 'base' && entry.content === '回滚演习：基线条目')
      && finalMemory.view.entries.some(entry => entry.logical_key === 'added' && entry.content === '回滚演习：回滚前追加条目')
      && !finalMemory.view.entries.some(entry => entry.logical_key === 'scratch')
      && finalMemory.view.prefetch_epoch === memoryAfterRollback.prefetch_epoch,
    {final: finalMemory.view, after: memoryAfterRollback});

  await kill(session);
  session = null;

  const result = {
    ...meta,
    finishedAt: new Date().toISOString(),
    ok: true,
    checks,
    snapshots: {
      initialSafety: safety0.view,
      initialEvidence: evidence0.view,
      faultSession: transcript.faultSession,
      safetyAfterL1Kill: safetyBeforeKill,
      evidenceAfterL1: evidenceAfterL1.view,
      safetyAfterRestart,
      evidenceAfterRestart,
      safetyBeforeRollback,
      memoryBeforeRollback,
      memoryAfterRollback,
      safetyBeforeFinalKill,
      finalSafety,
      finalEvidence,
      memoryAfterSecondRestart: memoryAfterSecondRestart.view,
      finalMemory: finalMemory.view,
    },
    transcript,
  };
  fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
  console.log(`[p6] ok ${checks.length} checks`);
  console.log('result: ' + path.join(out, 'result.json'));
} catch (error) {
  const result = {
    ...meta,
    finishedAt: new Date().toISOString(),
    ok: false,
    error: String(error?.message || error),
    checks,
    transcript,
  };
  fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
  console.error('[p6] FAIL ' + result.error);
  console.error(`checks passed: ${checks.filter(c => c.ok).length}, failed: ${checks.filter(c => !c.ok).length}`);
  console.error('result: ' + path.join(out, 'result.json'));
  if (session) await kill(session);
  process.exitCode = 1;
}
