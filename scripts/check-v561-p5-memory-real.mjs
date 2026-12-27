// V6.1 P5 6.1/6.2 evidence: seven-domain memory and D03 crash checkpoints on
// the real desktop host with an isolated data root.
//
// Launches the real `nai-v561-voice-workbench.exe` (WebView2 + Tauri invoke),
// drives `v561_memory` and `v561_playback_checkpoint_command` through CDP, and
// physically kills/restarts the host between checkpoint stages to verify crash
// recovery, process persistence, and duplicate-commit rejection.
//
// Usage:
//   node scripts/check-v561-p5-memory-real.mjs --out target-windows/tmp/v61-p5-memory-real
// Options:
//   --out <dir>    evidence dir (default target-windows/tmp/v61-p5-memory-real)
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
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p5-memory-real'));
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

const mem = (session, request) => invoke(session, 'v561_memory', {request});
const cp = (session, request) => invoke(session, 'v561_playback_checkpoint_command', {request});

const PLATFORM = '抖音';
const ROOM_A = 'room-a';
const ROOM_B = 'room-b';
const U1 = 'u-1';
const U2 = 'u-2';

function entryByKey(view, key) {
  return (view?.entries || []).find(entry => entry.key === key) || null;
}
function activeByTask(view, taskId) {
  return (view?.active || []).find(record => record.task_id === taskId) || null;
}
function clearedByTask(view, taskId) {
  return (view?.cleared || []).filter(record => record.task_id === taskId);
}
function dispositionByTask(view, taskId) {
  return (view?.dispositions || []).filter(record => record.task_id === taskId);
}

fs.mkdirSync(out, {recursive: true});
fs.mkdirSync(dataRoot, {recursive: true});
if (!fs.existsSync(exe)) {
  console.error('executable missing: ' + exe);
  process.exit(1);
}

const startedAt = new Date().toISOString();
const transcript = {};
const meta = {startedAt, exe, dataRoot, platform: PLATFORM, roomA: ROOM_A, roomB: ROOM_B, uidA: U1, uidB: U2};
let session = null;
let launcher = 0;

try {
  // ---- Launch 1: memory isolation/correction/forget + prepare crash task A ----
  session = await launch(`l${++launcher}-memory`);
  const initial = expectOk(await mem(session, {action: 'status'}), 'initial memory status');
  transcript.initialMemory = initial;
  assert('initial schema and seven domains',
    initial.view.schema_version === 1 && initial.view.domains.length === 7
      && initial.view.entries.length === 0 && initial.view.temp_context_count === 0
      && initial.view.played_fact_count === 0 && initial.view.resume === null
      && initial.view.prefetch_epoch === 0,
    initial.view);

  const remember = async (session, payload, name) => expectOk(await mem(session, {action: 'remember', ...payload}), name);
  let res = await remember(session, {
    domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U1, logical_key: 'nickname',
    source: 'operator:acceptance', scope: 'decision', content: '阿甲：偏好夜航与热茶', expires_at_ms: null,
  }, 'remember audience u1 room-a');
  const keyU1 = `audience|${PLATFORM}|${ROOM_A}|${U1}|nickname`;
  assert('audience u1 stored version 1 and bumped prefetch epoch',
    res.view.entries.length === 1 && entryByKey(res.view, keyU1)?.version === 1
      && entryByKey(res.view, keyU1)?.content === '阿甲：偏好夜航与热茶'
      && res.view.prefetch_epoch === 1,
    res.view);

  await remember(session, {
    domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U2, logical_key: 'nickname',
    source: 'operator:acceptance', scope: 'decision', content: '阿甲：偏好山谷电台', expires_at_ms: null,
  }, 'remember same-name u2 room-a');
  const keyU2 = `audience|${PLATFORM}|${ROOM_A}|${U2}|nickname`;
  const qU1 = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U1, scope: 'decision',
  }), 'query u1 room-a');
  const qU2 = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U2, scope: 'decision',
  }), 'query u2 room-a');
  assert('same-name different UID isolates audience memory',
    qU1.matches?.length === 1 && qU1.matches[0].key === keyU1 && qU1.matches[0].content === '阿甲：偏好夜航与热茶'
      && qU2.matches?.length === 1 && qU2.matches[0].key === keyU2 && qU2.matches[0].content === '阿甲：偏好山谷电台',
    {u1: qU1.matches, u2: qU2.matches});

  await remember(session, {
    domain: 'audience', platform: PLATFORM, room: ROOM_B, uid: U1, logical_key: 'nickname',
    source: 'operator:acceptance', scope: 'decision', content: '房间B的u1：偏好海图', expires_at_ms: null,
  }, 'remember audience u1 room-b');
  const keyRoomB = `audience|${PLATFORM}|${ROOM_B}|${U1}|nickname`;
  const qRoomA = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U1, scope: 'decision',
  }), 'query room-a u1');
  const qRoomB = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_B, uid: U1, scope: 'decision',
  }), 'query room-b u1');
  assert('same UID in different rooms does not mix',
    qRoomA.matches?.length === 1 && qRoomA.matches[0].key === keyU1
      && qRoomB.matches?.length === 1 && qRoomB.matches[0].key === keyRoomB,
    {roomA: qRoomA.matches, roomB: qRoomB.matches});

  expectErr(await mem(session, {
    action: 'remember', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: '',
    logical_key: 'nickname', source: 'operator:acceptance', scope: 'decision', content: '无 UID 观众', expires_at_ms: null,
  }), 'audience memory requires UID', 'MEMORY_IDENTITY_REQUIRED');
  res = expectOk(await mem(session, {
    action: 'temporary-context', platform: PLATFORM, room: ROOM_A, source: 'bridge:missing-uid',
    content: '无 UID 的弹幕只作临时上下文', ttl_ms: 350,
  }), 'missing-UID temporary context');
  const qMissing = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: '', scope: 'decision',
  }), 'query audience with empty UID');
  assert('missing UID stays out of audience domain',
    res.view.temp_context_count === 1 && qMissing.matches?.length === 0
      && res.view.entries.length === 3 && !res.view.entries.some(entry => entry.subject.uid === ''),
    res.view);

  await remember(session, {
    domain: 'work', platform: PLATFORM, room: ROOM_A, uid: U1, logical_key: 'task-note',
    source: 'operator:acceptance', scope: 'summary', content: '工作域：本轮验收记录', expires_at_ms: null,
  }, 'remember work scope summary');
  await remember(session, {
    domain: 'program', platform: PLATFORM, room: ROOM_A, uid: '', logical_key: 'arc',
    source: 'operator:acceptance', scope: 'summary', content: '节目摘要：夜航第一期', expires_at_ms: null,
  }, 'remember program scope summary');
  await remember(session, {
    domain: 'persona', platform: PLATFORM, room: ROOM_A, uid: '', logical_key: 'tone',
    source: 'operator:acceptance', scope: 'summary', content: '人设：温和克制', expires_at_ms: null,
  }, 'remember persona scope summary');
  const qScopeMismatch = expectOk(await mem(session, {
    action: 'query', domain: 'program', platform: PLATFORM, room: ROOM_A, uid: '', scope: 'decision',
  }), 'query program with mismatched scope');
  const summary = expectOk(await mem(session, {action: 'summary', scope: 'summary'}), 'summary summary-scope');
  assert('usable scope filters entries and summary only returns program/story/persona',
    qScopeMismatch.matches?.length === 0 && summary.matches?.length === 2
      && summary.matches.every(entry => entry.domain === 'program' || entry.domain === 'persona')
      && summary.matches.some(entry => entry.domain === 'program' && entry.content === '节目摘要：夜航第一期')
      && summary.matches.some(entry => entry.domain === 'persona' && entry.content === '人设：温和克制'),
    {mismatch: qScopeMismatch.matches, summary: summary.matches});

  res = expectOk(await mem(session, {
    action: 'record-played-fact', program_id: 'night-01', branch_id: 'main', domain: 'program',
    platform: PLATFORM, room: ROOM_A, uid: U1, source: 'operator:acceptance', version: 1,
    content: '已播出：第一段（只追加）',
  }), 'record played fact');
  assert('played fact appended', res.view.played_fact_count === 1, res.view);

  expectErr(await mem(session, {
    action: 'commit-resume', program_id: 'night-01', branch_id: 'main', version: 1,
    sample_offset: 4800, sentence_index: 2, playback_state: 'Partial', source: 'operator:acceptance',
  }), 'Partial resume is rejected', 'MEMORY_INCOMPLETE_PLAYBACK');
  expectErr(await mem(session, {
    action: 'commit-resume', program_id: 'night-01', branch_id: 'main', version: 1,
    sample_offset: 4800, sentence_index: 2, playback_state: 'Unknown', source: 'operator:acceptance',
  }), 'Unknown resume is rejected', 'MEMORY_INCOMPLETE_PLAYBACK');
  res = expectOk(await mem(session, {
    action: 'commit-resume', program_id: 'night-01', branch_id: 'main', version: 1,
    sample_offset: 4800, sentence_index: 2, playback_state: 'Complete', source: 'operator:acceptance',
  }), 'Complete resume commits');
  const resumeCommitted = JSON.parse(JSON.stringify(res.view.resume));
  assert('resume cursor committed for Complete only',
    res.view.resume?.program_id === 'night-01' && res.view.resume?.branch_id === 'main'
      && res.view.resume?.version === 1 && res.view.resume?.sample_offset === 4800
      && res.view.resume?.sentence_index === 2,
    res.view.resume);

  const epochBeforeCorrect = res.view.prefetch_epoch;
  res = expectOk(await mem(session, {
    action: 'correct', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U1,
    logical_key: 'nickname', source: 'operator:correction', scope: 'decision',
    content: '阿甲：偏好夜航、热茶与轻音乐（纠错）', expires_at_ms: null,
  }), 'correct audience u1');
  const epochAfterCorrect = res.view.prefetch_epoch;
  const qCorrected = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U1, scope: 'decision',
  }), 'query corrected u1');
  const checkOldCorrect = expectOk(await mem(session, {action: 'check-prefetch', epoch: epochBeforeCorrect}), 'check old prefetch after correct');
  const checkNewCorrect = expectOk(await mem(session, {action: 'check-prefetch', epoch: epochAfterCorrect}), 'check new prefetch after correct');
  assert('correction bumps version and invalidates old prefetch only',
    entryByKey(res.view, keyU1)?.version === 2
      && entryByKey(res.view, keyU1)?.content === '阿甲：偏好夜航、热茶与轻音乐（纠错）'
      && res.view.history_len >= 1 && epochAfterCorrect === epochBeforeCorrect + 1
      && checkOldCorrect.prefetch_valid === false && checkNewCorrect.prefetch_valid === true
      && qCorrected.matches?.length === 1 && qCorrected.matches[0].version === 2,
    {entry: entryByKey(res.view, keyU1), history: res.view.history_len, old: checkOldCorrect.prefetch_valid, fresh: checkNewCorrect.prefetch_valid});

  const epochBeforeForget = res.view.prefetch_epoch;
  res = expectOk(await mem(session, {
    action: 'forget', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U2, logical_key: 'nickname',
  }), 'forget audience u2');
  const qForgotten = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U2, scope: 'decision',
  }), 'query forgotten u2');
  const checkOldForget = expectOk(await mem(session, {action: 'check-prefetch', epoch: epochBeforeForget}), 'check old prefetch after forget');
  assert('forget removes entry, adds tombstone and invalidates old prefetch',
    entryByKey(res.view, keyU2) === null && res.view.tombstone_count === 1
      && qForgotten.matches?.length === 0
      && res.view.prefetch_epoch === epochBeforeForget + 1 && checkOldForget.prefetch_valid === false,
    {tombstone: res.view.tombstone_count, epoch: res.view.prefetch_epoch, old: checkOldForget.prefetch_valid});
  expectErr(await mem(session, {
    action: 'forget', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U2, logical_key: 'nickname',
  }), 'second forget reports not found', 'MEMORY_NOT_FOUND');

  const expiringKey = `session|${PLATFORM}|${ROOM_A}|${U1}|expiring`;
  await remember(session, {
    domain: 'session', platform: PLATFORM, room: ROOM_A, uid: U1, logical_key: 'expiring',
    source: 'operator:acceptance', scope: 'decision', content: '将过期条目', expires_at_ms: Date.now() + 250,
  }, 'remember expiring session entry');
  res = expectOk(await mem(session, {
    action: 'temporary-context', platform: PLATFORM, room: ROOM_A, source: 'bridge:ttl-expiring',
    content: '短 TTL 临时上下文', ttl_ms: 250,
  }), 'short TTL temporary context');
  assert('temporary context pending before expiry', res.view.temp_context_count >= 1 && res.view.temp_context_count <= 2, res.view.temp_context_count);
  await sleep(500);
  const qExpired = expectOk(await mem(session, {
    action: 'query', domain: 'session', platform: PLATFORM, room: ROOM_A, uid: U1, scope: 'decision',
  }), 'query expired entry before purge');
  assert('expired entry hidden from query before purge', qExpired.matches?.length === 0, qExpired.matches);
  const epochBeforePurge = res.view.prefetch_epoch;
  res = expectOk(await mem(session, {action: 'purge-expired'}), 'purge expired');
  assert('purge removes expired entry and temp contexts without changing resume or played facts',
    entryByKey(res.view, expiringKey) === null && res.view.temp_context_count === 0
      && res.view.tombstone_count === 2 && res.view.prefetch_epoch === epochBeforePurge + 1
      && res.view.played_fact_count === 1
      && JSON.stringify(res.view.resume) === JSON.stringify(resumeCommitted),
    {tombstone: res.view.tombstone_count, temp: res.view.temp_context_count, resume: res.view.resume, played: res.view.played_fact_count});
  const snapshotAfterMemory = JSON.parse(JSON.stringify(res.view));

  // Prepare crash point A (pending synthesis) in launch 1, then kill the host.
  res = expectOk(await cp(session, {
    action: 'prepare', task_id: 'crash-pending-synthesis', epoch: 1, expected_samples: 4800,
  }), 'prepare crash-pending-synthesis');
  assert('crash-pending-synthesis prepared submitted', res.state === 'submitted' && activeByTask(res.view, 'crash-pending-synthesis')?.state === 'submitted', res);
  await kill(session);
  session = null;

  // ---- Launch 2: memory survives restart; restart clears task A; prepare B ----
  session = await launch(`l${++launcher}-after-restart`);
  const afterRestart = expectOk(await mem(session, {action: 'status'}), 'memory status after restart');
  transcript.afterRestartMemory = afterRestart;
  const checkpointEpoch = snapshotAfterMemory.prefetch_epoch;
  const checkPersistedEpoch = expectOk(await mem(session, {action: 'check-prefetch', epoch: checkpointEpoch}), 'check persisted prefetch epoch');
  const checkStaleEpoch = expectOk(await mem(session, {action: 'check-prefetch', epoch: checkpointEpoch - 1}), 'check stale prefetch epoch after restart');
  const qAfter = expectOk(await mem(session, {
    action: 'query', domain: 'audience', platform: PLATFORM, room: ROOM_A, uid: U1, scope: 'decision',
  }), 'query u1 after restart');
  const summaryAfter = expectOk(await mem(session, {action: 'summary', scope: 'summary'}), 'summary after restart');
  assert('memory entries/resume/tombstones/played facts persist across real process restart',
    afterRestart.view.entries.length === snapshotAfterMemory.entries.length
      && afterRestart.view.tombstone_count === snapshotAfterMemory.tombstone_count
      && afterRestart.view.temp_context_count === 0
      && afterRestart.view.played_fact_count === 1
      && afterRestart.view.prefetch_epoch === checkpointEpoch
      && JSON.stringify(afterRestart.view.resume) === JSON.stringify(resumeCommitted)
      && entryByKey(afterRestart.view, keyU1)?.content === '阿甲：偏好夜航、热茶与轻音乐（纠错）'
      && entryByKey(afterRestart.view, keyU2) === null
      && qAfter.matches?.length === 1 && qAfter.matches[0].version === 2
      && summaryAfter.matches?.length === 2
      && checkPersistedEpoch.prefetch_valid === true && checkStaleEpoch.prefetch_valid === false,
    {memory: afterRestart.view, qAfter: qAfter.matches});
  expectErr(await mem(session, {
    action: 'commit-resume', program_id: 'night-01', branch_id: 'main', version: 1,
    sample_offset: 7200, sentence_index: 3, playback_state: 'Partial', source: 'operator:acceptance',
  }), 'Partial resume still rejected after restart', 'MEMORY_INCOMPLETE_PLAYBACK');

  res = expectOk(await cp(session, {action: 'status'}), 'checkpoint status after restart A');
  assert('pending-synthesis task persisted as submitted with zero samples',
    activeByTask(res.view, 'crash-pending-synthesis')?.state === 'submitted'
      && activeByTask(res.view, 'crash-pending-synthesis')?.last_played_sample === 0,
    res.view);
  res = expectOk(await cp(session, {action: 'restart'}), 'restart after pending-synthesis crash');
  assert('restart clears pending-synthesis task before any sample',
    res.state === null && activeByTask(res.view, 'crash-pending-synthesis') === null
      && clearedByTask(res.view, 'crash-pending-synthesis').some(record => record.reason === 'restart-before-first-sample')
      && res.view.restart_epoch === 1 && res.view.committed_tx_count === 0,
    res.view);
  expectErr(await cp(session, {action: 'sample', task_id: 'crash-pending-synthesis', epoch: 1, sample_offset: 1200}),
    'old epoch rejected after restart', 'CHECKPOINT_STALE_EPOCH');

  res = expectOk(await cp(session, {action: 'prepare', task_id: 'crash-synthesized-not-played', epoch: 1, expected_samples: 4800}),
    'prepare crash-synthesized-not-played');
  res = expectOk(await cp(session, {action: 'synthesized', task_id: 'crash-synthesized-not-played', epoch: 1}),
    'synthesized crash-synthesized-not-played');
  assert('synthesized-not-played persisted before kill',
    activeByTask(res.view, 'crash-synthesized-not-played')?.synthesized === true
      && activeByTask(res.view, 'crash-synthesized-not-played')?.last_played_sample === 0,
    res.view);
  await kill(session);
  session = null;

  // ---- Launch 3: restart clears synthesized-not-played; prepare C after first sample ----
  session = await launch(`l${++launcher}-synth-crash`);
  res = expectOk(await cp(session, {action: 'status'}), 'checkpoint status after restart B');
  assert('synthesized-not-played task persisted synthesized without samples',
    activeByTask(res.view, 'crash-synthesized-not-played')?.synthesized === true
      && activeByTask(res.view, 'crash-synthesized-not-played')?.state === 'submitted',
    res.view);
  res = expectOk(await cp(session, {action: 'restart'}), 'restart after synthesized-not-played crash');
  assert('restart clears synthesized-but-unplayed task without partial/unknown or commit',
    activeByTask(res.view, 'crash-synthesized-not-played') === null
      && clearedByTask(res.view, 'crash-synthesized-not-played').some(record => record.reason === 'restart-before-first-sample')
      && res.view.committed_tx_count === 0 && res.view.restart_epoch === 2,
    res.view);
  expectOk(await cp(session, {action: 'prepare', task_id: 'crash-after-first-sample', epoch: 1, expected_samples: 4800}),
    'prepare crash-after-first-sample');
  expectOk(await cp(session, {action: 'synthesized', task_id: 'crash-after-first-sample', epoch: 1}),
    'synthesized crash-after-first-sample');
  res = expectOk(await cp(session, {action: 'sample', task_id: 'crash-after-first-sample', epoch: 1, sample_offset: 1200}),
    'sample crash-after-first-sample');
  assert('after-first-sample persisted playing with 1200 samples',
    activeByTask(res.view, 'crash-after-first-sample')?.state === 'playing'
      && activeByTask(res.view, 'crash-after-first-sample')?.last_played_sample === 1200,
    res.view);
  await kill(session);
  session = null;

  // ---- Launch 4: restart marks Partial; prepare D after last sample before commit ----
  session = await launch(`l${++launcher}-first-sample-crash`);
  res = expectOk(await cp(session, {action: 'status'}), 'checkpoint status after restart C');
  assert('after-first-sample task persisted playing before restart',
    activeByTask(res.view, 'crash-after-first-sample')?.state === 'playing'
      && activeByTask(res.view, 'crash-after-first-sample')?.last_played_sample === 1200,
    res.view);
  res = expectOk(await cp(session, {action: 'restart'}), 'restart after first-sample crash');
  assert('restart marks partial with last played sample and cancels prefetch',
    activeByTask(res.view, 'crash-after-first-sample')?.state === 'partial'
      && activeByTask(res.view, 'crash-after-first-sample')?.last_played_sample === 1200
      && activeByTask(res.view, 'crash-after-first-sample')?.prefetch_cancelled === true
      && res.view.committed_tx_count === 0 && res.view.restart_epoch === 3,
    res.view);
  expectErr(await cp(session, {action: 'sample', task_id: 'crash-after-first-sample', epoch: 1, sample_offset: 2400}),
    'partial crash old epoch rejected', 'CHECKPOINT_STALE_EPOCH');
  expectErr(await cp(session, {action: 'device-complete', task_id: 'crash-after-first-sample', epoch: 1, confirmed_samples: 4800}),
    'partial crash late receipt rejected', 'CHECKPOINT_STALE_EPOCH');
  expectOk(await cp(session, {action: 'prepare', task_id: 'crash-last-sample-before-commit', epoch: 1, expected_samples: 4800}),
    'prepare crash-last-sample-before-commit');
  expectOk(await cp(session, {action: 'synthesized', task_id: 'crash-last-sample-before-commit', epoch: 1}),
    'synthesized crash-last-sample-before-commit');
  res = expectOk(await cp(session, {action: 'sample', task_id: 'crash-last-sample-before-commit', epoch: 1, sample_offset: 4800}),
    'sample crash-last-sample-before-commit');
  assert('last sample persisted before commit', activeByTask(res.view, 'crash-last-sample-before-commit')?.last_played_sample === 4800, res.view);
  await kill(session);
  session = null;

  // ---- Launch 5: restart marks Unknown; explicit dispositions and dedup ----
  session = await launch(`l${++launcher}-last-sample-crash`);
  res = expectOk(await cp(session, {action: 'status'}), 'checkpoint status after restart D');
  assert('last-sample-before-commit persisted playing before restart',
    activeByTask(res.view, 'crash-last-sample-before-commit')?.state === 'playing'
      && activeByTask(res.view, 'crash-last-sample-before-commit')?.last_played_sample === 4800,
    res.view);
  res = expectOk(await cp(session, {action: 'restart'}), 'restart after last-sample crash');
  assert('restart marks unknown for unverifiable pre-commit task without committing',
    activeByTask(res.view, 'crash-last-sample-before-commit')?.state === 'unknown'
      && activeByTask(res.view, 'crash-last-sample-before-commit')?.prefetch_cancelled === true
      && res.view.committed_tx_count === 0 && res.view.restart_epoch === 4,
    res.view);
  res = expectOk(await cp(session, {
    action: 'resolve-unknown', task_id: 'crash-last-sample-before-commit',
    disposition: 'explicit-complete-after-verification', verified_samples: 4800,
  }), 'explicit complete after verification');
  assert('verified explicit disposition commits exactly once',
    res.state === 'complete' && activeByTask(res.view, 'crash-last-sample-before-commit')?.state === 'complete'
      && res.view.committed_tx_count === 1
      && dispositionByTask(res.view, 'crash-last-sample-before-commit')
        .some(record => record.reason === 'explicit-complete-after-verification'),
    res.view);
  expectErr(await cp(session, {
    action: 'resolve-unknown', task_id: 'crash-last-sample-before-commit',
    disposition: 'explicit-discard', verified_samples: null,
  }), 'resolved complete task cannot be resolved again', 'CHECKPOINT_STATE_CONFLICT');
  res = expectOk(await cp(session, {
    action: 'device-complete', task_id: 'crash-last-sample-before-commit', epoch: 1, confirmed_samples: 4800,
  }), 'duplicate device-complete after explicit commit is idempotent');
  assert('duplicate receipt does not double commit',
    res.view.committed_tx_count === 1
      && activeByTask(res.view, 'crash-last-sample-before-commit')?.state === 'complete',
    res.view);
  expectOk(await cp(session, {action: 'prepare', task_id: 'crash-discard-unknown', epoch: 1, expected_samples: 4800}),
    'prepare crash-discard-unknown');
  expectOk(await cp(session, {action: 'synthesized', task_id: 'crash-discard-unknown', epoch: 1}),
    'synthesized crash-discard-unknown');
  expectOk(await cp(session, {action: 'sample', task_id: 'crash-discard-unknown', epoch: 1, sample_offset: 4800}),
    'sample crash-discard-unknown');
  await kill(session);
  session = null;

  // ---- Launch 6: discard Unknown, normal complete dedup, stale epoch, final persistence ----
  session = await launch(`l${++launcher}-discard-and-dedup`);
  res = expectOk(await cp(session, {action: 'status'}), 'checkpoint status after restart E');
  assert('discard-unknown task persisted playing before restart',
    activeByTask(res.view, 'crash-discard-unknown')?.state === 'playing', res.view);
  res = expectOk(await cp(session, {action: 'restart'}), 'restart for discard-unknown');
  assert('restart marks discard-unknown task unknown',
    activeByTask(res.view, 'crash-discard-unknown')?.state === 'unknown'
      && res.view.committed_tx_count === 1 && res.view.restart_epoch === 5,
    res.view);
  res = expectOk(await cp(session, {
    action: 'resolve-unknown', task_id: 'crash-discard-unknown',
    disposition: 'explicit-discard', verified_samples: null,
  }), 'explicit discard of unknown');
  assert('explicit discard clears task with disposition trace and no commit',
    res.state === null && activeByTask(res.view, 'crash-discard-unknown') === null
      && clearedByTask(res.view, 'crash-discard-unknown').some(record => record.reason === 'explicit-discard')
      && dispositionByTask(res.view, 'crash-discard-unknown').some(record => record.reason === 'explicit-discard')
      && res.view.committed_tx_count === 1
      && activeByTask(res.view, 'crash-last-sample-before-commit')?.state === 'complete',
    res.view);
  expectOk(await cp(session, {action: 'prepare', task_id: 'normal-complete-dedup', epoch: 1, expected_samples: 4800}),
    'prepare normal-complete-dedup');
  expectOk(await cp(session, {action: 'synthesized', task_id: 'normal-complete-dedup', epoch: 1}),
    'synthesized normal-complete-dedup');
  expectOk(await cp(session, {action: 'sample', task_id: 'normal-complete-dedup', epoch: 1, sample_offset: 2400}),
    'sample normal-complete-dedup');
  res = expectOk(await cp(session, {
    action: 'device-complete', task_id: 'normal-complete-dedup', epoch: 1, confirmed_samples: 4800,
  }), 'complete normal-complete-dedup');
  assert('normal device complete commits once',
    res.state === 'complete' && res.view.committed_tx_count === 2
      && activeByTask(res.view, 'normal-complete-dedup')?.state === 'complete',
    res.view);
  res = expectOk(await cp(session, {
    action: 'device-complete', task_id: 'normal-complete-dedup', epoch: 1, confirmed_samples: 4800,
  }), 'duplicate normal complete receipt is idempotent');
  assert('repeated device complete keeps committed transaction count',
    res.view.committed_tx_count === 2
      && activeByTask(res.view, 'normal-complete-dedup')?.state === 'complete',
    res.view);
  expectErr(await cp(session, {action: 'prepare', task_id: 'normal-complete-dedup', epoch: 2, expected_samples: 4800}),
    'stale epoch after complete rejected', 'CHECKPOINT_STALE_EPOCH');
  const finalCheckpoint = expectOk(await cp(session, {action: 'status'}), 'final checkpoint status');
  const finalMemory = expectOk(await mem(session, {action: 'status'}), 'final memory status');
  transcript.finalCheckpoint = finalCheckpoint;
  transcript.finalMemory = finalMemory;
  assert('final checkpoint keeps complete tasks and traces all four crash points',
    finalCheckpoint.view.committed_tx_count === 2 && finalCheckpoint.view.restart_epoch === 5
      && activeByTask(finalCheckpoint.view, 'crash-last-sample-before-commit')?.state === 'complete'
      && activeByTask(finalCheckpoint.view, 'normal-complete-dedup')?.state === 'complete'
      && activeByTask(finalCheckpoint.view, 'crash-pending-synthesis') === null
      && activeByTask(finalCheckpoint.view, 'crash-synthesized-not-played') === null
      && activeByTask(finalCheckpoint.view, 'crash-after-first-sample')?.state === 'partial'
      && activeByTask(finalCheckpoint.view, 'crash-discard-unknown') === null,
    finalCheckpoint.view);
  assert('final memory still holds persisted entries/resume',
    finalMemory.view.entries.length === snapshotAfterMemory.entries.length
      && JSON.stringify(finalMemory.view.resume) === JSON.stringify(resumeCommitted)
      && finalMemory.view.played_fact_count === 1,
    finalMemory.view);

  await kill(session);
  session = null;

  const result = {
    ...meta,
    finishedAt: new Date().toISOString(),
    ok: true,
    checks,
    snapshots: {
      afterMemory: snapshotAfterMemory,
      afterRestart: afterRestart.view,
      finalMemory: finalMemory.view,
      finalCheckpoint: finalCheckpoint.view,
    },
    transcript,
  };
  fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
  console.log(`[p5] ok ${checks.length} checks`);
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
  console.error('[p5] FAIL ' + result.error);
  console.error(`checks passed: ${checks.filter(c => c.ok).length}, failed: ${checks.filter(c => !c.ok).length}`);
  console.error('result: ' + path.join(out, 'result.json'));
  if (session) await kill(session);
  process.exitCode = 1;
}
