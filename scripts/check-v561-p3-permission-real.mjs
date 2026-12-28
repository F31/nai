#!/usr/bin/env node
// V6.1 P3 (umbrella 4.2) skill-permission and human-exception-timeout evidence
// on the real desktop host.
//
// Complements the earlier P3 scripts (bridge / HTTP / private trial / real
// text-model chat) with the two remaining 4.2 aspects:
//   - skill authorization and revocation: narrative-library denied before
//     authorization, expired/missing authorization refused, authorization ->
//     real TTS narration from the authorized directory -> `remove-reference`
//     mid-sentence -> commit fails `NARRATIVE_UNAUTHORIZED`, checkpoint turns
//     unknown, restart refused `NARRATIVE_UNKNOWN_POSITION`, `clear-unknown`
//     then refused `NARRATIVE_REFERENCE_UNAVAILABLE`; story-skill and interact
//     gates without a started topic / bridge; unattended-safety gates without
//     a session;
//   - human exception timeout: (a) smart chat with `speak_refusal:false` where
//     the real text model answers `human` -> row marked `needs_human` (no
//     speech), then after the 30 s comment TTL the row is `expired` with state
//     still `needs_human`, no late auto review/speech, and late `preview` /
//     `confirm` are refused (`BRIDGE_COMMENT_STALE` / `LIVE_REVIEW_STALE`);
//     (b) unattended-safety `open-exception` -> `tick` past
//     `human_exception_timeout_ms` on the real wall clock -> outcome
//     `human-exception-timeout` with both `end` (session ends, `no-response-end`
//     silence) and `skip` (session stays running/armed, no silence).
//
// The chat comments are synthetic loopback TCP v1 events written by this
// script, not comments from a real live room. The text model is the operator-
// configured model in the default root (`workbench.text_models`, seeded into
// an isolated data root and nothing else); this script makes a small bounded
// number of real model calls. It never claims a real-platform 30-minute mixed
// session or avatar evidence.
//
// Writes <out>/result.json, <out>/activity.ndjson and <out>/exe.stderr.log.
//
// Usage:
//   node scripts/check-v561-p3-permission-real.mjs --out target-windows/tmp/v61-p3-permission-real
// Options:
//   --out <dir>        evidence dir (recreated fresh; default target-windows/tmp/v61-p3-permission-real)
//   --exe <path>       desktop exe (default target-windows/build/debug/nai-v561-voice-workbench.exe)
//   --model-db <path>  sqlite holding `workbench.text_models` (default %LOCALAPPDATA%/nai-v561/nai.db)
//   --attempts <n>     max attempts for the model `human` decision (default 3)
//
// Requires the local TTS service (http://127.0.0.1:8080/health) and
// NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox in environments that need it.
import {spawn, execFileSync} from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import {DatabaseSync} from 'node:sqlite';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : fallback;
};
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p3-permission-real'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-v561-voice-workbench.exe'));
const dataRoot = path.join(out, 'data');
const modelDb = path.resolve(option('--model-db', path.join(process.env.LOCALAPPDATA || '', 'nai-v561', 'nai.db')));
const MAX_ATTEMPTS = Math.max(1, Math.min(4, Number(option('--attempts', '3')) || 3));
const portFile = path.join(out, 'event_port.txt');
const stderrPath = path.join(out, 'exe.stderr.log');
const libraryDir = path.join(out, 'library');
const extraArgs = (process.env.NAI_V561_WEBVIEW2_EXTRA_ARGS || '').trim();

const HUMAN_LINES = ['转人工', '我要找人工客服', '帮我转接人工客服', '请转人工处理'];
const PREFS = {
  mode: 'mixed',
  persona: '亲切',
  rules: '回复必须极短，最多 6 个汉字，不要标点以外的符号，不要表情',
  blocked_words: [],
  max_reply_chars: 24,
  refusal: '这个先不聊，晚点再说。',
  speak_refusal: false,
  remember_gifters: false,
};
const FAQ_ENTRIES = [
  {question: '有什么节目', answer: '今晚有夜航故事。', confirmed: true},
  {question: 'A款规格', answer: 'A 款容量为 500 毫升。', subject: 'A款', follow_up: '它能放洗碗机吗', confirmed: true},
];
const LIBRARY_FILES = {
  'a.txt': '夜航开始了。今晚风很轻。我们慢慢聊。',
  'b.txt': '第二篇开始了。故事继续。',
};
const PREFLIGHT = {clock_valid: true, route_ready: true, authorized: true, content_available: true, call_cap_remaining: 10};

const sleep = (ms) => new Promise(resolve => setTimeout(resolve, ms));
const now = () => Date.now();
const tsSec = () => now() / 1000;

fs.rmSync(out, {recursive: true, force: true});
fs.mkdirSync(libraryDir, {recursive: true});
for (const [name, text] of Object.entries(LIBRARY_FILES)) {
  fs.writeFileSync(path.join(libraryDir, name), text, 'utf8');
}
fs.mkdirSync(out, {recursive: true});
fs.writeFileSync(stderrPath, '', 'utf8');
const activityPath = path.join(out, 'activity.ndjson');
fs.writeFileSync(activityPath, '', 'utf8');
const startedAt = now();
const family = {version: 1, startedAt, exe, dataRoot, out, libraryDir};
const logEvent = (kind, data) => fs.appendFileSync(activityPath, JSON.stringify({t: now(), kind, ...data}) + '\n', 'utf8');
const checks = [];
const snapshots = {};
function check(name, passed, detail) {
  const entry = {name, passed: !!passed};
  if (detail !== undefined) entry.detail = detail;
  checks.push(entry);
  logEvent('check', entry);
  if (!passed) console.error(`[FAIL] ${name} :: ${JSON.stringify(detail ?? '').slice(0, 700)}`);
}
function must(condition, message) {
  if (!condition) throw new Error('MUST: ' + message);
}
function snap(name, view) {
  snapshots[name] = view;
  logEvent('snapshot', {name});
}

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
function sha256(file) {
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
}
const traceLines = () => fs.readFileSync(stderrPath, 'utf8').split(/\r?\n/).filter(line => line.startsWith('voice-check '));
const lineForEvent = (line, id) => new RegExp(`event=${id}(?:\\s|$)`).test(line);

function seedTextModels(dbPath, sourcePath) {
  if (!fs.existsSync(sourcePath)) throw new Error('model db missing: ' + sourcePath);
  const source = new DatabaseSync(sourcePath, {readOnly: true});
  let row;
  try {
    row = source.prepare("SELECT value_json, updated_at FROM settings WHERE key = 'workbench.text_models'").get();
  } finally {
    source.close();
  }
  if (!row || typeof row.value_json !== 'string') throw new Error('workbench.text_models missing in ' + sourcePath);
  const db = new DatabaseSync(dbPath);
  try {
    db.prepare(
      "INSERT INTO settings (key, value_json, updated_at) VALUES ('workbench.text_models', ?, ?) " +
      'ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at',
    ).run(row.value_json, row.updated_at);
  } finally {
    db.close();
  }
  return {bytes: Buffer.byteLength(row.value_json, 'utf8'), catalog: JSON.parse(row.value_json)};
}

async function ttsHealth() {
  try {
    const res = await fetch('http://127.0.0.1:8080/health', {signal: AbortSignal.timeout(4000)});
    const body = await res.json();
    return {ok: res.ok && body.status === 'ok' && body.backend === 'cuda', detail: body};
  } catch (error) {
    return {ok: false, error: String(error?.message || error)};
  }
}

class EventServer {
  constructor() {
    this.server = null;
    this.socket = null;
    this.connections = 0;
    this.linesSent = 0;
  }
  async start(port) {
    this.server = net.createServer(socket => {
      this.connections++;
      this.socket = socket;
      socket.setNoDelay(true);
      socket.on('data', () => {});
      socket.on('error', () => {});
      socket.write(JSON.stringify({
        v: 1, id: `hello-${this.connections}`, ts: tsSec(), platform: '抖音', kind: 'LiveStatus',
        room: {id: 'roomA', generation: 1}, data: {live: true, name: '夜航测试间'}, body: '直播中',
      }) + '\n');
    });
    await new Promise((resolve, reject) => {
      this.server.once('error', reject);
      this.server.listen(port, '127.0.0.1', resolve);
    });
    this.port = this.server.address().port;
    return this.port;
  }
  write(items) {
    if (!this.socket) throw new Error('event source: no active connection');
    this.linesSent += items.length;
    this.socket.write(items.map(item => JSON.stringify(item)).join('\n') + '\n');
  }
  async stop() {
    if (this.socket) this.socket.destroy();
    this.socket = null;
    if (this.server) await new Promise(resolve => this.server.close(() => resolve()));
  }
}
const chatEnv = (id, content, uid) => ({
  v: 1, id, ts: tsSec(), platform: '抖音', kind: 'Chat',
  room: {id: 'roomA', generation: 1},
  actor: {nick: `观众${uid.slice(-3)}`, uid},
  data: {content},
});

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
        resolve: value => { clearTimeout(timer); resolve(value); },
        reject: error => { clearTimeout(timer); reject(error); },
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
    try { this.ws.close(); } catch {}
  }
}

async function waitForTarget(port, timeoutMs) {
  const deadline = now() + timeoutMs;
  let lastError = '';
  while (now() < deadline) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const target = targets.find(t => t.type === 'page' && (t.url || '').includes('v561-voice'));
      if (target && target.webSocketDebuggerUrl) return target;
    } catch (error) {
      lastError = String(error?.message || error);
    }
    await sleep(300);
  }
  throw new Error('DevTools target not available: ' + lastError);
}
async function waitForShell(cdp, timeoutMs) {
  const deadline = now() + timeoutMs;
  while (now() < deadline) {
    try {
      if (await cdp.evaluate(`!!document.querySelector('#side .rail')`)) return;
    } catch {}
    await sleep(250);
  }
  throw new Error('night shell did not render');
}

const INVOKE = 'window.__TAURI__.core.invoke';
let cdp = null;
let child = null;
let server = null;
let stopped = false;

async function call(command, payload, timeoutMs = 45000) {
  const expression = `(async () => { try { const value = await ${INVOKE}(${JSON.stringify(command)}, ${JSON.stringify(payload ?? {})}); return {ok: true, value: value === undefined ? null : value}; } catch (error) { return {ok: false, error: String(error)}; } })()`;
  const started = now();
  const res = await cdp.evaluate(expression, timeoutMs);
  res.ms = now() - started;
  return res;
}
async function inbox(action, extra = {}, timeoutMs = 45000) {
  const res = await call('v561_live_inbox', {action, ...extra}, timeoutMs);
  logEvent('call', {command: 'v561_live_inbox', action, ok: res.ok, error: res.ok ? null : res.error, ms: res.ms});
  return res;
}
async function inboxOk(action, extra = {}) {
  const res = await inbox(action, extra);
  must(res.ok, `v561_live_inbox ${action}: ${res.error}`);
  return res.value;
}
async function status() {
  // `v561_live_inbox status` returns BUSY while another host task briefly holds
  // the trial lock (e.g. a concurrent UI `v561_live_status` poll); retry that.
  for (let i = 0; i < 60; i++) {
    const res = await inbox('status');
    if (res.ok) return res.value;
    if (String(res.error).includes('BUSY')) { await sleep(50); continue; }
    must(false, 'v561_live_inbox status: ' + res.error);
  }
  throw new Error('v561_live_inbox status stayed BUSY');
}
const rowsOf = (view) => (view && Array.isArray(view.comments)) ? view.comments : [];
const rowById = (view, id) => rowsOf(view).find(row => row.id === id) || null;
const rowByContent = (view, content) => rowsOf(view).find(row => row.content === content) || null;
const detailOf = (res) => ({ok: res.ok, error: res.error ?? null, value: res.ok ? res.value : undefined, ms: res.ms});

let exitInfo = null;
let stopAttempted = false;

try {
  must(fs.existsSync(exe), 'executable missing: ' + exe);
  family.exeSha256 = sha256(exe);
  const tts = await ttsHealth();
  family.tts = tts;
  check('env.tts_healthy', tts.ok === true, tts);

  // ---- isolated data root: smoke init + seed ONLY workbench.text_models ----
  const smoke = execFileSync(exe, ['--smoke', '--data-root', dataRoot], {encoding: 'utf8', timeout: 120000});
  check('env.smoke_ready', String(smoke).includes('WORKBENCH_VOICE_SMOKE_READY'), String(smoke).trim().split(/\r?\n/).slice(-2));
  const seeded = seedTextModels(path.join(dataRoot, 'nai.db'), modelDb);
  family.seeded = {bytes: seeded.bytes, active: seeded.catalog?.active, models: Object.keys(seeded.catalog?.models || {})};
  check('env.seeded_only_text_model', !!seeded.catalog?.active && seeded.bytes > 0 && seeded.bytes <= 8192, family.seeded);

  // ---- loopback v1 event source + port file ----
  server = new EventServer();
  const eventPort = await server.start(await freePort());
  family.eventPort = eventPort;
  fs.writeFileSync(portFile, String(eventPort) + '\n', 'utf8');

  // ---- launch real host ----
  const debugPort = await freePort();
  const profileDir = path.join(out, 'webview2-profile');
  fs.mkdirSync(profileDir, {recursive: true});
  child = spawn(exe, ['--data-root', dataRoot], {
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      ...process.env,
      NAI_TRACE_VOICE: '1',
      NAI_DANMAKU_EVENT_PORT_FILE: portFile,
      LOCALAPPDATA: profileDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${debugPort}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  child.stderr.on('data', chunk => fs.appendFileSync(stderrPath, chunk));
  child.on('exit', (code, signal) => { exitInfo = {code, signal}; });
  const target = await waitForTarget(debugPort, 40000);
  cdp = await Cdp.connect(target.webSocketDebuggerUrl);
  await waitForShell(cdp, 30000);
  await sleep(600);

  // ---- phase 0: fresh-root permission state ----
  let ready = null;
  for (let i = 0; i < 60; i++) {
    const res = await inbox('status');
    if (res.ok) { ready = res.value; break; }
    await sleep(500);
  }
  must(ready, 'v561_live_inbox status never became ready');
  snap('initial', ready);
  check('initial.inbox_defaults',
    ready.listening === false && ready.direct === false && ready.voice_mode === false
      && ready.smart_review === false && ready.auto_speak === false
      && ready.conversation === false && ready.mixed === false
      && rowsOf(ready).length === 0 && ready.review === null && ready.voice === null
      && ready.narration === null && ready.last_timing === null
      && ready.conversation_revision === 0 && ready.gift_revision === 0,
    {listening: ready.listening, smart: ready.smart_review, rows: rowsOf(ready).length});

  const libEmpty = await call('v561_narrative_library', {request: {action: 'list'}});
  must(libEmpty.ok, 'narrative library list: ' + libEmpty.error);
  snap('library_initial', libEmpty.value);
  check('initial.library_empty',
    Array.isArray(libEmpty.value.references) && libEmpty.value.references.length === 0
      && libEmpty.value.entries === 0 && libEmpty.value.remaining_in_round === 0
      && libEmpty.value.used_in_round === 0 && libEmpty.value.history === 0
      && libEmpty.value.checkpoint === null && libEmpty.value.round === 1,
    {references: libEmpty.value.references.length, entries: libEmpty.value.entries, round: libEmpty.value.round});

  const story0 = await call('v561_story_skill', {request: {action: 'status'}});
  must(story0.ok, 'story status: ' + story0.error);
  snap('story_initial', story0.value);
  check('initial.story_empty',
    story0.value.view.topic === '' && story0.value.view.version === 0
      && story0.value.view.active_branch === null && story0.value.view.branches.length === 0
      && story0.value.view.votes.length === 0 && story0.value.view.history_len === 0
      && story0.value.generator_ready === true && story0.value.permit_open === true,
    {topic: story0.value.view.topic, version: story0.value.view.version, generator_ready: story0.value.generator_ready, permit_open: story0.value.permit_open});

  const safety0 = await call('v561_unattended_safety', {request: {action: 'status'}});
  must(safety0.ok, 'safety status: ' + safety0.error);
  snap('safety_initial', safety0.value);
  check('initial.safety_empty',
    safety0.value.view.lifecycle === null && safety0.value.view.session_id === null
      && safety0.value.view.policy === null && safety0.value.view.pending_exception === null
      && safety0.value.view.outcomes.length === 0 && safety0.value.view.silences.length === 0
      && safety0.value.view.output === 'muted' && safety0.value.view.lease_epoch === 0
      && safety0.value.view.recovery === 'clear',
    {lifecycle: safety0.value.view.lifecycle, output: safety0.value.view.output, epoch: safety0.value.view.lease_epoch});

  const semanticRead = await call('v561_semantic_settings', {request: {action: 'read'}});
  must(semanticRead.ok, 'semantic settings read: ' + semanticRead.error);
  snap('semantic_read', semanticRead.value);
  const activeName = semanticRead.value?.active;
  const activeModel = activeName ? semanticRead.value.models?.[activeName] : null;
  check('model.active_configured', !!activeName && !!activeModel
    && typeof activeModel.base_url === 'string' && activeModel.base_url.startsWith('http')
    && typeof activeModel.model === 'string' && activeModel.model.length > 0
    && typeof activeModel.deadline_ms === 'number' && activeModel.deadline_ms >= 100 && activeModel.deadline_ms <= 15000
    && !('api_key_ref' in activeModel) && !JSON.stringify(semanticRead.value).includes('ciphertext'),
    {active: activeName, model: activeModel});

  // ---- phase A: every skill gate refuses before authorization ----
  const begin0 = await call('v561_live_begin_library', {});
  check('library.deny_before_authorize', begin0.ok === false && begin0.error === 'NARRATIVE_REFERENCE_UNAVAILABLE', detailOf(begin0));

  const lib = async (request) => await call('v561_narrative_library', {request});
  const addMissing = await lib({action: 'add-reference', path: path.join(out, 'no-such-dir'), authorized_until_ms: null});
  const addExpired = await lib({action: 'add-reference', path: libraryDir, authorized_until_ms: now() - 1000});
  const removeUnknown = await lib({action: 'remove-reference', path: path.join(out, 'no-such-dir')});
  check('library.add_missing_rejected', addMissing.ok === false && addMissing.error === 'NARRATIVE_REFERENCE_UNAVAILABLE', detailOf(addMissing));
  check('library.add_expired_rejected', addExpired.ok === false && addExpired.error === 'NARRATIVE_AUTHORIZATION_EXPIRED', detailOf(addExpired));
  check('library.remove_unknown_rejected', removeUnknown.ok === false && removeUnknown.error === 'NARRATIVE_REFERENCE_NOT_FOUND', detailOf(removeUnknown));
  const libAfterDenied = await lib({action: 'list'});
  check('library.no_partial_state', libAfterDenied.ok === true
    && libAfterDenied.value.references.length === 0 && libAfterDenied.value.entries === 0
    && libAfterDenied.value.remaining_in_round === 0 && libAfterDenied.value.checkpoint === null
    && libAfterDenied.value.history === 0,
    {references: libAfterDenied.value?.references?.length, entries: libAfterDenied.value?.entries});

  const story = async (request) => await call('v561_story_skill', {request});
  const storyGates = {
    generate: await story({action: 'generate-paragraph'}),
    revoke_active: await story({action: 'revoke-active'}),
    revoke_branch: await story({action: 'revoke-branch', branch_id: 'b-1-1'}),
    play: await story({action: 'play-paragraph', branch_id: 'b-1-1', version: 1}),
  };
  check('story.gates_without_topic',
    storyGates.generate.ok === false && storyGates.generate.error === 'STORY_NOT_STARTED'
      && storyGates.revoke_active.ok === false && storyGates.revoke_active.error === 'STORY_NOT_STARTED'
      && storyGates.revoke_branch.ok === false && storyGates.revoke_branch.error === 'STORY_NOT_FOUND'
      && storyGates.play.ok === false && storyGates.play.error === 'STORY_STALE_BRANCH',
    Object.fromEntries(Object.entries(storyGates).map(([k, r]) => [k, r.ok ? 'ok' : r.error])));
  const storyCfgBad = await story({action: 'set-config', config: {paragraph_min_secs: 40, paragraph_max_secs: 20, sentence_min_secs: 3, sentence_max_secs: 8, chars_per_second: 16}});
  const storyFallback = await story({action: 'fallback', reason: 'whatever', has_authorized_fallback: false});
  check('story.config_and_fallback_guards',
    storyCfgBad.ok === false && storyCfgBad.error === 'STORY_CONFIG_INVALID'
      && storyFallback.ok === false && storyFallback.error === 'STORY_FAILURE_UNCLASSIFIED',
    {config: storyCfgBad.ok ? 'ok' : storyCfgBad.error, fallback: storyFallback.ok ? 'ok' : storyFallback.error});

  const interactGates = {
    enable_smart: await inbox('enable_smart'),
    enable_auto_speak: await inbox('enable_auto_speak'),
    enable_auto_gifts: await inbox('enable_auto_gifts'),
    preview: await inbox('preview', {id: 1}),
    confirm: await inbox('confirm', {id: 1}),
  };
  check('interact.gates_before_start',
    interactGates.enable_smart.ok === false && interactGates.enable_smart.error === 'BRIDGE_DISABLED'
      && interactGates.enable_auto_speak.ok === false && interactGates.enable_auto_speak.error === 'BRIDGE_DISABLED'
      && interactGates.enable_auto_gifts.ok === false && interactGates.enable_auto_gifts.error === 'GIFT_AUTO_UNAVAILABLE'
      && interactGates.preview.ok === false && interactGates.preview.error === 'BRIDGE_DISABLED'
      && interactGates.confirm.ok === false && interactGates.confirm.error === 'BRIDGE_DISABLED',
    Object.fromEntries(Object.entries(interactGates).map(([k, r]) => [k, r.ok ? 'ok' : r.error])));

  const safety = async (request) => await call('v561_unattended_safety', {request});
  const safetyOpen0 = await safety({action: 'open-exception'});
  const safetyTick0 = await safety({action: 'tick'});
  check('safety.gates_without_session',
    safetyOpen0.ok === false && safetyOpen0.error === 'SAFETY_SESSION_NOT_RUNNING'
      && safetyTick0.ok === false && safetyTick0.error === 'SAFETY_SESSION_NOT_RUNNING',
    {open: safetyOpen0.ok ? 'ok' : safetyOpen0.error, tick: safetyTick0.ok ? 'ok' : safetyTick0.error});

  // ---- phase B: authorize -> real narration -> revoke mid-sentence ----
  const added = await lib({action: 'add-reference', path: libraryDir, authorized_until_ms: null});
  must(added.ok, 'add-reference: ' + added.error);
  snap('library_authorized', added.value);
  check('library.authorize',
    added.value.references.length === 1 && added.value.references[0].status === null
      && added.value.references[0].files === 2 && added.value.references[0].authorized_until_ms === null
      && added.value.entries === 2 && added.value.remaining_in_round === 2 && added.value.history === 0,
    {references: added.value.references.length, files: added.value.references[0]?.files, entries: added.value.entries});
  const addedAgain = await lib({action: 'add-reference', path: libraryDir, authorized_until_ms: null});
  check('library.authorize_idempotent', addedAgain.ok === true
    && addedAgain.value.references.length === 1 && addedAgain.value.entries === 2
    && addedAgain.value.remaining_in_round === 2,
    {references: addedAgain.value?.references?.length, entries: addedAgain.value?.entries});

  const beginLibrary = await call('v561_live_begin_library', {});
  must(beginLibrary.ok, 'v561_live_begin_library: ' + beginLibrary.error);
  let playingView = null;
  for (let i = 0; i < 20; i++) {
    const view = await status();
    if (view.narration) {
      if (view.voice?.busy === true || i > 10) { playingView = view; break; }
      if (!playingView) playingView = view;
    }
    await sleep(100);
  }
  must(playingView && playingView.narration, 'narration did not start');
  snap('narration_started', {narration: playingView.narration, voice: playingView.voice, voice_mode: playingView.voice_mode, listening: playingView.listening});
  const programId = playingView.narration.program?.content_id ?? null;
  check('library.narration_started',
    playingView.voice_mode === true && playingView.listening === true
      && playingView.narration.story === false
      && typeof playingView.narration.position === 'number' && playingView.narration.position >= 1
      && [2, 3].includes(playingView.narration.total)
      && typeof programId === 'string' && /^[0-9a-f]{32}$/.test(programId)
      && playingView.narration.program?.round === 1 && playingView.narration.failure === null,
    {position: playingView.narration.position, total: playingView.narration.total, program: playingView.narration.program, voice: playingView.voice});

  // revoke while the first sentence is still playing (TTS takes >1s per sentence)
  const revokeStart = now();
  const removed = await lib({action: 'remove-reference', path: libraryDir});
  must(removed.ok, 'remove-reference: ' + removed.error);
  check('library.revoke_removes',
    removed.value.references.length === 0 && removed.value.entries === 0
      && removed.value.remaining_in_round === 0 && removed.value.used_in_round === 0,
    {references: removed.value.references.length, entries: removed.value.entries, checkpoint: removed.value.checkpoint});

  let failedView = null;
  for (let i = 0; i < 120; i++) {
    const view = await status();
    if (!view.narration || view.narration.failure) { failedView = view; break; }
    await sleep(150);
  }
  must(failedView, 'narration failure never observed');
  const failureWaited = now() - revokeStart;
  snap('narration_failed', failedView.narration ?? null);
  check('library.revoke_fails_commit',
    failedView.narration?.failure === 'NARRATIVE_UNAUTHORIZED'
      && failedView.narration?.position === 1
      && failedView.narration?.program?.content_id === programId
      && failedView.voice?.busy === false && failedView.voice?.completed === true
      && failedView.voice?.code === 'COMPLETED',
    {waitedMs: failureWaited, narration: failedView.narration, voice: failedView.voice});

  // no further sentence may start after the failed commit
  const positionAtFailure = failedView.narration?.position ?? null;
  let busyAfterFailure = false;
  let positionChanged = false;
  for (let i = 0; i < 10; i++) {
    await sleep(300);
    const view = await status();
    if (view.voice?.busy === true) busyAfterFailure = true;
    if (view.narration && view.narration.position !== positionAtFailure) positionChanged = true;
    if (view.narration?.failure !== 'NARRATIVE_UNAUTHORIZED') positionChanged = true;
  }
  check('library.revoke_no_further_speech',
    busyAfterFailure === false && positionChanged === false,
    {busyAfterFailure, positionChanged, positionAtFailure});

  const libUnknown = await lib({action: 'list'});
  check('library.checkpoint_unknown',
    libUnknown.ok === true && libUnknown.value.references.length === 0 && libUnknown.value.entries === 0
      && libUnknown.value.checkpoint?.unknown === true && libUnknown.value.checkpoint?.pending === false
      && libUnknown.value.checkpoint?.content_id === programId,
    libUnknown.value?.checkpoint ?? null);
  snap('library_unknown', libUnknown.value);

  const beginUnknown = await call('v561_live_begin_library', {});
  check('library.unknown_blocks_restart',
    beginUnknown.ok === false && beginUnknown.error === 'NARRATIVE_UNKNOWN_POSITION', detailOf(beginUnknown));

  const cleared = await lib({action: 'clear-unknown'});
  const beginRevoked = await call('v561_live_begin_library', {});
  check('library.clear_unknown_denied',
    cleared.ok === true && cleared.value.checkpoint === null
      && beginRevoked.ok === false && beginRevoked.error === 'NARRATIVE_REFERENCE_UNAVAILABLE',
    {clearedCheckpoint: cleared.ok ? cleared.value.checkpoint : null, begin: beginRevoked.ok ? 'ok' : beginRevoked.error});

  const stoppedLibrary = await inbox('stop');
  stopped = true;
  stopAttempted = true;
  must(stoppedLibrary.ok, 'stop after library: ' + stoppedLibrary.error);
  check('library.stop_clears_inbox',
    stoppedLibrary.value.listening === false && stoppedLibrary.value.voice_mode === false
      && stoppedLibrary.value.narration === null && rowsOf(stoppedLibrary.value).length === 0
      && stoppedLibrary.value.last_timing === null
      && (stoppedLibrary.value.voice === null || stoppedLibrary.value.voice.busy === false),
    {listening: stoppedLibrary.value.listening, voice_mode: stoppedLibrary.value.voice_mode, narration: stoppedLibrary.value.narration});

  // ---- phase C: real model `human` -> `needs_human` exception -> 30 s TTL ----
  const faqRead = await call('v561_confirmed_faq_catalog', {request: {action: 'read'}});
  must(faqRead.ok, 'faq read: ' + faqRead.error);
  const faqSave = await call('v561_confirmed_faq_catalog', {request: {action: 'save', expected: faqRead.value.edit_version, entries: FAQ_ENTRIES}});
  must(faqSave.ok, 'faq save: ' + faqSave.error);
  const faqPublish = await call('v561_confirmed_faq_catalog', {request: {action: 'publish', expected: faqSave.value.edit_version}});
  check('chat.faq_published', faqPublish.ok === true && faqPublish.value.published_revision === 1
    && faqPublish.value.entries.length === 2, faqPublish.ok ? {revision: faqPublish.value.published_revision, entries: faqPublish.value.entries.length} : detailOf(faqPublish));
  must(faqPublish.ok, 'faq publish: ' + faqPublish.error);

  const configured = await inbox('configure_conversation', {conversationPreferences: PREFS, expectedRevision: 0});
  must(configured.ok, 'configure_conversation: ' + configured.error);
  const prefsView = configured.value.conversation_preferences;
  check('chat.prefs_speak_refusal_false',
    configured.value.conversation_revision === 1 && prefsView.mode === 'mixed'
      && prefsView.persona === PREFS.persona && prefsView.rules === PREFS.rules
      && prefsView.max_reply_chars === 24 && prefsView.refusal === PREFS.refusal
      && prefsView.speak_refusal === false && prefsView.remember_gifters === false,
    {revision: configured.value.conversation_revision, prefs: prefsView});

  const startVoice = await inbox('start_voice');
  must(startVoice.ok, 'start_voice: ' + startVoice.error);
  let connectedView = null;
  for (let i = 0; i < 60; i++) {
    const view = await status();
    if (view.stream_connected === true && view.stream_port === eventPort) { connectedView = view; break; }
    await sleep(200);
  }
  must(connectedView, 'subscription bridge did not connect to the port-file source');
  check('live.start_voice_connected',
    startVoice.value.listening === true && startVoice.value.direct === true
      && startVoice.value.voice_mode === true && startVoice.value.smart_review === false
      && connectedView.stream_connected === true && connectedView.stream_port === eventPort,
    {direct: connectedView.direct, stream_port: connectedView.stream_port, eventPort});
  const mixed = await inbox('start_mixed');
  must(mixed.ok, 'start_mixed: ' + mixed.error);
  check('live.start_mixed',
    mixed.value.voice_mode === true && mixed.value.conversation === true && mixed.value.mixed === true
      && mixed.value.listening === true && mixed.value.stream_connected === true
      && mixed.value.smart_review === false && mixed.value.auto_speak === false,
    {voice_mode: mixed.value.voice_mode, conversation: mixed.value.conversation, mixed: mixed.value.mixed});
  const smart = await inbox('enable_smart');
  must(smart.ok, 'enable_smart: ' + smart.error);
  const autoSpeak = await inbox('enable_auto_speak');
  must(autoSpeak.ok, 'enable_auto_speak: ' + autoSpeak.error);
  check('live.enable_smart_auto_speak',
    smart.value.smart_review === true && smart.value.auto_speak === false
      && autoSpeak.value.smart_review === true && autoSpeak.value.auto_speak === true
      && autoSpeak.value.conversation_preferences.speak_refusal === false,
    {smart: autoSpeak.value.smart_review, auto: autoSpeak.value.auto_speak});

  const attempts = [];
  let accepted = null;
  let acceptedMark = 0;
  let acceptedAt = 0;
  for (let i = 0; i < Math.min(HUMAN_LINES.length, MAX_ATTEMPTS); i++) {
    const content = HUMAN_LINES[i];
    const id = `perm-human-${i + 1}`;
    const mark = traceLines().length;
    const attemptStart = now();
    server.write([chatEnv(id, content, `u-7${i}1`)]);
    let row = null;
    for (let j = 0; j < 280; j++) {
      const view = await status();
      row = rowByContent(view, content);
      if (row && !['pending', 'speaking', 'queued_review', 'candidate'].includes(row.state)) break;
      await sleep(150);
    }
    await sleep(400);
    const view = await status();
    row = row ? (rowByContent(view, content) ?? row) : null;
    const fresh = traceLines().slice(mark).filter(line => row && lineForEvent(line, row.id));
    const decisionLine = fresh.find(line => / chat=(?!start(?:\s|$))/.test(line));
    const decisionMatch = decisionLine ? / chat=(\S+)/.exec(decisionLine) : null;
    const completedLine = fresh.find(line => / completed=/.test(line));
    const timing = view.last_timing && row && view.last_timing.event_id === row.id ? view.last_timing : null;
    const attempt = {
      content,
      row: row ? {id: row.id, state: row.state, expired: row.expired} : null,
      decision: decisionMatch ? decisionMatch[1] : null,
      completed: !!completedLine,
      timing,
      voice: view.voice,
      elapsedMs: now() - attemptStart,
      trace: fresh.map(line => line.replace(/^voice-check \d+ /, '')),
    };
    attempts.push(attempt);
    logEvent('attempt', {scenario: 'human', ...attempt});
    if (row && row.state === 'needs_human' && attempt.decision === 'human') {
      accepted = attempt;
      acceptedMark = traceLines().length;
      acceptedAt = now();
      break;
    }
  }
  snap('human_attempts', attempts);
  const acceptedOk = !!accepted && accepted.row?.state === 'needs_human' && accepted.decision === 'human';
  check('human.needs_human_marked', acceptedOk,
    attempts.map(a => ({content: a.content, row: a.row, decision: a.decision, completed: a.completed, elapsedMs: a.elapsedMs})));
  check('human.human_no_speech', !!accepted && accepted.completed === false
    && accepted.timing === null
    && accepted.row?.state !== 'human_fallback'
    && accepted.row?.state !== 'model_answered' && accepted.row?.state !== 'answered',
    accepted ? {row: accepted.row, decision: accepted.decision, completed: accepted.completed, timing: accepted.timing, voice: accepted.voice} : null);
  check('human.speak_refusal_false_branch', acceptedOk
    && accepted.row?.state === 'needs_human' && accepted.timing === null,
    accepted ? {row: accepted.row, decision: accepted.decision, timing: accepted.timing} : null);
  must(accepted, 'model never returned a human decision within attempts');

  // wait for the 30 s comment TTL to expire the needs_human row
  let expiredRow = null;
  let expiredView = null;
  for (let i = 0; i < 240; i++) {
    const view = await status();
    const row = rowById(view, accepted.row.id);
    if (row && row.expired === true) { expiredRow = row; expiredView = view; break; }
    await sleep(200);
  }
  const expiryWaited = now() - acceptedAt;
  snap('human_expired', {row: expiredRow && {id: expiredRow.id, state: expiredRow.state, expired: expiredRow.expired}, waitedMs: expiryWaited, view: expiredView ? {voice: expiredView.voice, last_timing: expiredView.last_timing, listening: expiredView.listening, comments: rowsOf(expiredView).map(r => ({id: r.id, state: r.state, expired: r.expired}))} : null});
  check('human.exception_timed_out',
    !!expiredRow && expiredRow.state === 'needs_human' && expiredRow.expired === true
      && expiryWaited >= 5000 && expiryWaited <= 45000,
    {row: expiredRow && {id: expiredRow.id, state: expiredRow.state, expired: expiredRow.expired}, waitedMs: expiryWaited});

  const previewExpired = await inbox('preview', {id: accepted.row.id});
  const confirmExpired = await inbox('confirm', {id: accepted.row.id});
  check('human.expired_preview_stale', previewExpired.ok === false && previewExpired.error === 'BRIDGE_COMMENT_STALE', detailOf(previewExpired));
  check('human.expired_confirm_stale', confirmExpired.ok === false && confirmExpired.error === 'LIVE_REVIEW_STALE', detailOf(confirmExpired));

  // no late automatic review or speech after the exception timed out
  await sleep(6000);
  const lateView = await status();
  const lateLines = traceLines().slice(acceptedMark).filter(line => lineForEvent(line, accepted.row.id));
  const lateRow = rowById(lateView, accepted.row.id);
  check('human.no_late_auto_review',
    lateLines.length === 0 && !!lateRow && lateRow.state === 'needs_human' && lateRow.expired === true
      && lateView.voice?.busy !== true && (lateView.last_timing === null || lateView.last_timing.event_id !== accepted.row.id),
    {lateTrace: lateLines, row: lateRow && {id: lateRow.id, state: lateRow.state, expired: lateRow.expired}, voice: lateView.voice, timing: lateView.last_timing});

  const stopChat = await inbox('stop');
  must(stopChat.ok, 'stop after chat: ' + stopChat.error);

  // ---- phase D: human exception timeout in unattended safety (real wall clock) ----
  const badPolicy = await safety({
    action: 'begin', session_id: 'p3-perm-bad', hard_deadline_ms: now() + 60000,
    media_lease_ms: 30000, fault_grace_ms: 1000, human_exception_timeout_ms: 0, call_cap: 5,
    on_timeout: 'skip', on_budget_exhausted: 'fallback', batch_authorized: false, ...PREFLIGHT,
  });
  check('safety.policy_invalid', badPolicy.ok === false && badPolicy.error === 'SAFETY_POLICY_INVALID', detailOf(badPolicy));

  const beginEnd = await safety({
    action: 'begin', session_id: 'p3-perm-end', hard_deadline_ms: now() + 60000,
    media_lease_ms: 30000, fault_grace_ms: 1000, human_exception_timeout_ms: 1200, call_cap: 5,
    on_timeout: 'end', on_budget_exhausted: 'fallback', batch_authorized: false, ...PREFLIGHT,
  });
  must(beginEnd.ok, 'safety begin end: ' + beginEnd.error);
  check('safety.begin_end_session',
    beginEnd.value.view.lifecycle === 'running' && beginEnd.value.view.output === 'muted'
      && beginEnd.value.view.policy?.on_timeout === 'end'
      && beginEnd.value.view.policy?.human_exception_timeout_ms === 1200
      && beginEnd.value.view.pending_exception === null && beginEnd.value.view.lease_epoch === 1
      && beginEnd.value.view.preflight?.blocked?.length === 0,
    {lifecycle: beginEnd.value.view.lifecycle, output: beginEnd.value.view.output, epoch: beginEnd.value.view.lease_epoch, blocked: beginEnd.value.view.preflight?.blocked});

  const armEnd = await safety({action: 'arm', ...PREFLIGHT});
  must(armEnd.ok, 'safety arm end: ' + armEnd.error);
  check('safety.arm_end_session',
    armEnd.value.view.output === 'armed' && armEnd.value.view.lease_epoch === 2
      && armEnd.value.view.recovery === 'clear' && armEnd.value.view.lifecycle === 'running',
    {output: armEnd.value.view.output, epoch: armEnd.value.view.lease_epoch, recovery: armEnd.value.view.recovery});

  const openEnd = await safety({action: 'open-exception'});
  must(openEnd.ok, 'safety open exception end: ' + openEnd.error);
  const pendingEnd = openEnd.value.view.pending_exception;
  check('safety.exception_pending_deadline',
    !!pendingEnd && pendingEnd.deadline_at_ms - pendingEnd.opened_at_ms === 1200
      && openEnd.value.view.lifecycle === 'running' && openEnd.value.view.outcomes.length === 0,
    pendingEnd);
  const openEndAgain = await safety({action: 'open-exception'});
  check('safety.second_exception_rejected',
    openEndAgain.ok === false && openEndAgain.error === 'SAFETY_EXCEPTION_PENDING', detailOf(openEndAgain));
  const tickEarly = await safety({action: 'tick'});
  check('safety.tick_before_deadline',
    tickEarly.ok === true && tickEarly.value.view.pending_exception?.deadline_at_ms === pendingEnd.deadline_at_ms
      && tickEarly.value.view.outcomes.length === 0 && tickEarly.value.view.last_outcome === null
      && tickEarly.value.view.lifecycle === 'running',
    {pending: tickEarly.value.view.pending_exception, outcomes: tickEarly.value.view.outcomes.length});

  await sleep(Math.max(0, pendingEnd.deadline_at_ms - now() + 180));
  const tickEnd = await safety({action: 'tick'});
  must(tickEnd.ok, 'safety tick end: ' + tickEnd.error);
  const endView = tickEnd.value.view;
  const endSilence = endView.silences?.[0] ?? null;
  check('safety.timeout_end_silences',
    endView.pending_exception === null && endView.lifecycle === 'ended' && endView.output === 'muted'
      && endView.last_outcome?.trigger === 'human-exception-timeout' && endView.last_outcome?.action === 'end'
      && endView.outcomes.length === 1 && endView.silences.length === 1
      && endSilence?.cause === 'no-response-end' && endSilence.latency_ms >= 0
      && endView.max_silence_latency_ms === endSilence.latency_ms
      && endView.recovery === 'required',
    {lifecycle: endView.lifecycle, output: endView.output, last: endView.last_outcome, silences: endView.silences, recovery: endView.recovery});

  const tickEnded = await safety({action: 'tick'});
  check('safety.ended_rejects_tick', tickEnded.ok === false && tickEnded.error === 'SAFETY_SESSION_ENDED', detailOf(tickEnded));

  const beginSkip = await safety({
    action: 'begin', session_id: 'p3-perm-skip', hard_deadline_ms: now() + 60000,
    media_lease_ms: 30000, fault_grace_ms: 1000, human_exception_timeout_ms: 800, call_cap: 5,
    on_timeout: 'skip', on_budget_exhausted: 'fallback', batch_authorized: false, ...PREFLIGHT,
  });
  must(beginSkip.ok, 'safety begin skip: ' + beginSkip.error);
  check('safety.begin_skip_clears_state',
    beginSkip.value.view.lifecycle === 'running' && beginSkip.value.view.output === 'muted'
      && beginSkip.value.view.policy?.on_timeout === 'skip' && beginSkip.value.view.pending_exception === null
      && beginSkip.value.view.outcomes.length === 0 && beginSkip.value.view.silences.length === 0
      && beginSkip.value.view.lease_epoch === 3 && beginSkip.value.view.session_id === 'p3-perm-skip',
    {lifecycle: beginSkip.value.view.lifecycle, epoch: beginSkip.value.view.lease_epoch, silences: beginSkip.value.view.silences.length});
  const armSkip = await safety({action: 'arm', ...PREFLIGHT});
  must(armSkip.ok, 'safety arm skip: ' + armSkip.error);
  check('safety.arm_skip_session',
    armSkip.value.view.output === 'armed' && armSkip.value.view.lease_epoch === 4
      && armSkip.value.view.recovery === 'clear',
    {output: armSkip.value.view.output, epoch: armSkip.value.view.lease_epoch, recovery: armSkip.value.view.recovery});
  const openSkip = await safety({action: 'open-exception'});
  must(openSkip.ok, 'safety open exception skip: ' + openSkip.error);
  const pendingSkip = openSkip.value.view.pending_exception;
  check('safety.exception_pending_skip',
    !!pendingSkip && pendingSkip.deadline_at_ms - pendingSkip.opened_at_ms === 800,
    pendingSkip);
  await sleep(Math.max(0, pendingSkip.deadline_at_ms - now() + 150));
  const tickSkip = await safety({action: 'tick'});
  must(tickSkip.ok, 'safety tick skip: ' + tickSkip.error);
  const skipView = tickSkip.value.view;
  check('safety.timeout_skip_keeps_running',
    skipView.pending_exception === null && skipView.lifecycle === 'running' && skipView.output === 'armed'
      && skipView.last_outcome?.trigger === 'human-exception-timeout' && skipView.last_outcome?.action === 'skip'
      && skipView.outcomes.length === 1 && skipView.silences.length === 0 && skipView.recovery === 'clear',
    {lifecycle: skipView.lifecycle, output: skipView.output, last: skipView.last_outcome, silences: skipView.silences.length, recovery: skipView.recovery});
} catch (error) {
  family.error = String(error?.message || error);
  console.error('[p3-perm] error:', error?.stack || error);
} finally {
  if (!stopAttempted && cdp) {
    try { await call('v561_live_inbox', {action: 'stop'}, 15000); } catch {}
  }
  if (cdp) cdp.close();
  try {
    const bridgeLog = path.join(dataRoot, 'logs', 'danmaku-bridge.log');
    if (fs.existsSync(bridgeLog)) {
      family.bridgeLog = fs.readFileSync(bridgeLog, 'utf8').split(/\r?\n/).filter(Boolean).slice(-60);
    }
  } catch {}
  if (child && !child.killed) {
    try { execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], {stdio: 'ignore'}); } catch {}
  }
  if (server) { try { await server.stop(); } catch {} }
  try {
    const stderr = fs.readFileSync(stderrPath, 'utf8');
    const lines = stderr.split(/\r?\n/).filter(line => line.startsWith('voice-check '));
    family.stderrBytes = Buffer.byteLength(stderr, 'utf8');
    family.traceLines = lines.length;
    family.chatDecisions = lines.filter(line => / chat=/.test(line)).map(line => line.replace(/^voice-check \d+ /, ''));
    family.completions = lines.filter(line => / completed=true /.test(line)).length;
    family.settles = lines.filter(line => / settle /.test(line)).length;
  } catch {}
  family.exit = exitInfo;
  const failed = checks.filter(entry => !entry.passed).map(entry => entry.name);
  const result = {
    ...family,
    finishedAt: now(),
    elapsedMs: now() - startedAt,
    ok: failed.length === 0 && !family.error,
    checks,
    failed,
    snapshots,
  };
  fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
  console.log(`[p3-perm] ${result.ok ? 'ok' : 'FAIL'} checks=${checks.length} failed=${failed.length} elapsed=${result.elapsedMs}ms`);
  if (failed.length) console.log('failed:', failed.join(', '));
  process.exitCode = result.ok ? 0 : 1;
}
