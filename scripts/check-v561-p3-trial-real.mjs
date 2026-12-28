#!/usr/bin/env node
// V6.1 P3 private-trial (语音彩排 / 策略试算) evidence on the real host.
//
// Drives the real `nai-v561-voice-workbench.exe` against an isolated data root
// through the private-trial command family that no earlier real-host script
// covered: `v561_trial_enter` / `v561_trial_status` / `v561_trial_control`
// (`ask`, `displayed`, `preview_faq`, `confirm_faq`, `speak`, `speak_faq`,
// `bridge_start`, `bridge_status`, `bridge_preview`, `bridge_stop`, `mute`,
// `stop`, `leave`) / `v561_trial_semantic`, together with the conversation
// prefs revision flow (`configure_conversation`) that feeds them.
//
// The trial runs real TTS + device playback (the host spawns its own
// `--private-audition-control` child), so `v561_trial_status` is polled as
// protobuf `Event` frames and asserted for `COMPLETED` / `played==samples`.
// `bridge_preview` uses the HTTP listener bridge on a loopback non-8796 port
// (`configure_address`, `direct=false`) and POST /api/danmaku chat payloads.
//
// The chat payloads are synthetic test payloads, not comments from a real live
// room; the semantic model is not configured in the isolated root, so the
// semantic branch is expected to report `LLM_NOT_CONFIGURED`. This script
// never claims real-platform audience evidence or real LLM chat evidence.
//
// Writes <out>/result.json, <out>/activity.ndjson and
// <out>/exe.stderr.log.
//
// Usage:
//   node scripts/check-v561-p3-trial-real.mjs --out target-windows/tmp/v61-p3-trial-real
// Options:
//   --out <dir>       evidence dir (recreated fresh; default target-windows/tmp/v61-p3-trial-real)
//   --exe <path>      desktop exe (default target-windows/build/debug/nai-v561-voice-workbench.exe)
//   --data-root <dir> isolated data root (default <out>/data)
//
// Requires the local TTS service and NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox
// in environments that need it.
import {spawn, execFileSync} from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : fallback;
};
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p3-trial-real'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-v561-voice-workbench.exe'));
const dataRoot = path.resolve(option('--data-root', path.join(out, 'data')));
const activityPath = path.join(out, 'activity.ndjson');

const sleep = (ms) => new Promise(resolve => setTimeout(resolve, ms));
const now = () => Date.now();

fs.rmSync(out, {recursive: true, force: true});
fs.mkdirSync(out, {recursive: true});
fs.writeFileSync(activityPath, '', 'utf8');
const family = {version: 1, startedAt: now(), exe, exeSha256: null, node: process.version, dataRoot, out};

// Mirrors of the host defaults and the fixtures this script publishes.
const DEFAULT_PREFS = {
  mode: 'mixed',
  persona: '',
  remember_gifters: false,
  rules: '',
  blocked_words: [],
  max_reply_chars: null,
  refusal: '',
  speak_refusal: true,
};
const PREFS_DRAFT = {
  mode: 'mixed',
  persona: '  简洁友好  ',
  remember_gifters: false,
  rules: '不谈论竞对价格。',
  blocked_words: ['禁词'],
  max_reply_chars: 32,
  refusal: '这个先不聊。',
  speak_refusal: true,
};
const PREFS_SAVED = {...PREFS_DRAFT, persona: '简洁友好'};
const FAQ_ENTRIES = [
  {question: '有什么节目', answer: '今晚有夜航故事。', confirmed: true},
  {question: 'A款规格', answer: 'A 款容量为 500 毫升。', confirmed: true, subject: 'A款', follow_up: '它能放洗碗机吗'},
];
const ANSWER_PROGRAM = '今晚有夜航故事。';
const ANSWER_SPEC = 'A 款容量为 500 毫升。';
const KINDS = ['UNSPECIFIED', 'IDLE', 'STARTING', 'RUNNING', 'COMPLETED', 'CANCEL_REQUESTED', 'CANCELLED', 'FAILED'];
const TERMINAL = new Set(['COMPLETED', 'CANCELLED', 'FAILED']);

function canonical(value) {
  if (Array.isArray(value)) return value.map(canonical);
  if (value && typeof value === 'object') {
    const sorted = {};
    for (const key of Object.keys(value).sort()) sorted[key] = canonical(value[key]);
    return sorted;
  }
  return value;
}
function same(a, b) {
  return JSON.stringify(canonical(a)) === JSON.stringify(canonical(b));
}

function logEvent(kind, data) {
  fs.appendFileSync(activityPath, JSON.stringify({t: now(), kind, ...data}) + '\n', 'utf8');
}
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
function snap(name, value) {
  snapshots[name] = value;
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

// Minimal protobuf decoder for nai.studio.audition.v1.Event (see
// schemas/studio/audition_control.proto): varint / length-delimited fields only.
function decodeEvent(input) {
  const bytes = Array.isArray(input) ? input : Array.from(input || []);
  const out = {
    version: 0, requestSequence: 0, taskId: 0, kind: 'UNSPECIFIED', code: '',
    busy: false, configSelected: false, configLabel: '', timing: null,
  };
  let i = 0;
  const varint = () => {
    let result = 0;
    let shift = 0;
    for (;;) {
      if (i >= bytes.length) throw new Error('protobuf truncated');
      const b = bytes[i++];
      result += (b & 0x7f) * Math.pow(2, shift);
      if (!(b & 0x80)) break;
      shift += 7;
      if (shift > 63) throw new Error('protobuf varint too long');
    }
    return result;
  };
  const string = () => {
    const len = varint();
    const value = Buffer.from(bytes.slice(i, i + len)).toString('utf8');
    i += len;
    return value;
  };
  while (i < bytes.length) {
    const tag = varint();
    const field = tag >> 3;
    const wire = tag & 7;
    if (wire === 0) {
      const value = varint();
      if (field === 1) out.version = value;
      else if (field === 2) out.requestSequence = value;
      else if (field === 3) out.taskId = value;
      else if (field === 4) out.kind = KINDS[value] ?? String(value);
      else if (field === 6) out.busy = value !== 0;
      else if (field === 7) out.samples = value;
      else if (field === 8) out.playedSamples = value;
      else if (field === 9) out.configSelected = value !== 0;
    } else if (wire === 2) {
      if (field === 5) out.code = string();
      else if (field === 10) out.configLabel = string();
      else if (field === 11) {
        const len = varint();
        const end = i + len;
        const timing = {};
        while (i < end) {
          const t = varint();
          const f = t >> 3;
          const w = t & 7;
          if (w === 0) {
            const v = varint();
            if (f === 1) timing.ttsFirstPcmMs = v;
            else if (f === 2) timing.deviceFirstObservedMs = v;
            else if (f === 3) timing.terminalMs = v;
          } else if (w === 2) {
            const l = varint();
            i += l;
          } else break;
        }
        out.timing = timing;
      } else {
        const len = varint();
        i += len;
      }
    } else if (wire === 1) i += 8;
    else if (wire === 5) i += 4;
    else break;
  }
  return out;
}

// Raw HTTP so the script controls every header the bridge validates on
// POST /api/danmaku (same approach as the HTTP-ingress evidence script).
let httpPort = 0;
function rawHttp(text, timeoutMs = 4000) {
  return new Promise((resolve, reject) => {
    const socket = net.connect({host: '127.0.0.1', port: httpPort}, () => socket.write(text));
    let buffer = '';
    let settled = false;
    const finish = (extra = {}) => {
      if (settled) return;
      settled = true;
      socket.destroy();
      const status = Number((buffer.match(/^HTTP\/1\.1 (\d+)/) || [])[1] || 0);
      const split = buffer.indexOf('\r\n\r\n');
      let json = null;
      if (split >= 0) {
        try {
          json = JSON.parse(buffer.slice(split + 4));
        } catch {}
      }
      resolve({status, json, raw: buffer.slice(split >= 0 ? split + 4 : 0), ...extra});
    };
    socket.setEncoding('utf8');
    socket.on('data', chunk => { buffer += chunk; });
    socket.on('end', () => finish());
    socket.on('close', () => finish());
    socket.on('error', error => finish({error: String(error?.code || error)}));
    socket.setTimeout(timeoutMs, () => finish({timeout: true}));
  });
}
function httpPost(payload) {
  const body = typeof payload === 'string' ? payload : JSON.stringify(payload);
  const lines = [
    'POST /api/danmaku HTTP/1.1',
    'Host: 127.0.0.1',
    'Content-Type: application/json',
    `Content-Length: ${Buffer.byteLength(body)}`,
  ];
  return rawHttp(lines.join('\r\n') + '\r\n\r\n' + body);
}
const okQueued = (res) => res.status === 200 && res.json?.ok === true && res.json?.queued === true && res.json?.reason === 'queued';
const chat = (content, opts = {}) => ({platform: '抖音', content, nick: '彩排观众甲', uid: 't-1', ...opts});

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
    if (result.exceptionDetails) {
      throw new Error('evaluate failed: ' + (result.exceptionDetails.exception?.description || result.exceptionDetails.text));
    }
    return result.result.value;
  }
  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

async function waitForTarget(port, accept, timeoutMs) {
  const deadline = now() + timeoutMs;
  let lastError = '';
  while (now() < deadline) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const target = targets.find(t => t.type === 'page' && accept(t));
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

let cdp = null;
let host = null;
const INVOKE = 'window.__TAURI__.core.invoke';
async function call(command, payload, timeoutMs = 45000) {
  const expression = `(async () => { try { const value = await ${INVOKE}(${JSON.stringify(command)}, ${JSON.stringify(payload ?? {})}); return {ok: true, value: value === undefined ? null : value}; } catch (error) { return {ok: false, error: String(error)}; } })()`;
  return await cdp.evaluate(expression, timeoutMs);
}
async function inboxRaw(action, extra = {}, timeoutMs = 45000) {
  const res = await call('v561_live_inbox', {action, ...extra}, timeoutMs);
  logEvent('call', {command: 'v561_live_inbox', action, ok: res.ok, error: res.ok ? null : res.error});
  return res;
}
async function inboxOk(action, extra = {}) {
  const res = await inboxRaw(action, extra);
  must(res.ok, `v561_live_inbox ${action}: ${res.error}`);
  return res.value;
}
async function trialControl(epoch, action, extra = {}) {
  const res = await call('v561_trial_control', {epoch, action, ...extra});
  logEvent('call', {command: 'v561_trial_control', action, epoch, ok: res.ok, error: res.ok ? null : res.error});
  return res;
}
async function trialStatusRaw(epoch) {
  return await call('v561_trial_status', {epoch}, 15000);
}
async function trialStatus(epoch) {
  return await trialStatusRaw(epoch);
}

// Poll `v561_trial_status` (host wall clock) until the decoded Event satisfies
// `predicate`; keeps only state transitions so the evidence shows the real
// STARTING -> PLAYING/RUNNING -> COMPLETED (or CANCELLED) sequence.
async function pollTrial(epoch, predicate, opts = {}) {
  const timeout = opts.timeout ?? 15000;
  const interval = opts.interval ?? 150;
  const deadline = now() + timeout;
  const samples = [];
  let lastKey = '';
  let last = null;
  let lastError = null;
  let bad = null;
  while (now() < deadline) {
    const res = await trialStatusRaw(epoch);
    if (res.ok) {
      try {
        last = decodeEvent(res.value);
      } catch (error) {
        bad = String(error?.message || error);
        break;
      }
      const key = JSON.stringify([last.kind, last.code, last.busy, last.samples ?? null, last.playedSamples ?? null, last.requestSequence]);
      if (key !== lastKey) {
        lastKey = key;
        samples.push({t: now(), event: last});
      }
      if (predicate(last)) return {matched: true, event: last, samples, lastError, bad};
    } else {
      lastError = res.error;
    }
    await sleep(interval);
  }
  return {matched: false, event: last, samples, lastError, bad};
}
const isTerminal = (e) => !!e && e.busy === false && TERMINAL.has(e.kind);
const isComplete = (e) => isTerminal(e) && e.kind === 'COMPLETED' && e.code === 'COMPLETED'
  && typeof e.samples === 'number' && e.samples > 0 && e.playedSamples === e.samples;

async function waitInboxReady() {
  const deadline = now() + 20000;
  let res = null;
  while (now() < deadline) {
    res = await call('v561_live_inbox', {action: 'status'});
    if (res.ok) return res.value;
    await sleep(300);
  }
  must(false, 'v561_live_inbox status never became ready: ' + (res && res.error));
}
async function waitBridgeComment(epoch, predicate, timeoutMs = 8000) {
  const deadline = now() + timeoutMs;
  let last = null;
  while (now() < deadline) {
    const res = await trialControl(epoch, 'bridge_status');
    if (res.ok) {
      try {
        last = JSON.parse(res.value);
        const found = (last.comments || []).find(predicate);
        if (found) return {matched: true, comment: found, value: last};
      } catch {}
    }
    await sleep(150);
  }
  return {matched: false, comment: null, value: last};
}

async function launchHost() {
  const debugPort = await freePort();
  const profileDir = path.join(out, 'webview2-profile');
  fs.mkdirSync(profileDir, {recursive: true});
  const stderrPath = path.join(out, 'exe.stderr.log');
  fs.writeFileSync(stderrPath, '', 'utf8');
  const extraArgs = (process.env.NAI_V561_WEBVIEW2_EXTRA_ARGS || '').trim();
  const child = spawn(exe, ['--data-root', dataRoot], {
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      ...process.env,
      NAI_TRACE_VOICE: '1',
      LOCALAPPDATA: profileDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${debugPort}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  if (child.stderr) child.stderr.on('data', chunk => fs.appendFileSync(stderrPath, chunk));
  const info = {child, debugPort, stderrPath, exitInfo: null, spawnedAt: now()};
  child.on('exit', (code, signal) => { info.exitInfo = {code, signal, at: now()}; });
  const target = await waitForTarget(debugPort, t => (t.url || '').includes('v561-voice'), 40000);
  cdp = await Cdp.connect(target.webSocketDebuggerUrl);
  await waitForShell(cdp, 30000);
  await sleep(500);
  host = info;
  return info;
}
async function killHost(info) {
  if (cdp) {
    cdp.close();
    cdp = null;
  }
  try {
    execFileSync('taskkill', ['/PID', String(info.child.pid), '/T', '/F'], {stdio: 'ignore'});
  } catch {}
  const deadline = now() + 6000;
  while (now() < deadline && !info.exitInfo) await sleep(150);
  await sleep(250);
}

const parsed = (res) => {
  try {
    return res.ok && typeof res.value === 'string' ? JSON.parse(res.value) : null;
  } catch {
    return null;
  }
};
const detailOf = (res) => (res.ok ? res.value : {error: res.error});

let epoch = 0;
let secondEpoch = 0;
let playResults = {};

try {
  await launchHost();
  family.exitedEarly = host.exitInfo;
  const targetInfo = await (async () => {
    try {
      const version = await (await fetch(`http://127.0.0.1:${host.debugPort}/json/version`)).json();
      return {browser: version.Browser ?? null, userAgent: version['User-Agent'] ?? null};
    } catch (error) {
      return {error: String(error?.message || error)};
    }
  })();
  family.httpVersion = targetInfo;

  // ------------------------------------------------------------ phase 0
  const v0 = await waitInboxReady();
  const tts0 = await call('v561_tts_settings', {request: {action: 'read'}});
  const semantic0 = await call('v561_semantic_settings', {request: {action: 'read'}});
  snap('initial', {inbox: v0, tts: tts0, semantic: semantic0});
  check('initial.inbox_defaults', v0.listening === false && v0.direct === false && v0.voice_mode === false
    && v0.address === 'http://127.0.0.1:8796' && v0.comments.length === 0 && v0.review === null
    && v0.conversation === false && v0.mixed === false && v0.smart_review === false
    && v0.auto_speak === false && v0.muted === false && v0.takeover === false,
  {address: v0.address, listening: v0.listening, voice_mode: v0.voice_mode});
  check('initial.prefs_defaults', same(v0.conversation_preferences, DEFAULT_PREFS)
    && v0.conversation_revision === 0 && v0.gift_revision === 0,
  {prefs: v0.conversation_preferences, conversation_revision: v0.conversation_revision, gift_revision: v0.gift_revision});
  check('initial.semantic_unconfigured', semantic0.ok && (semantic0.value?.active ?? null) === null
    && Object.keys(semantic0.value?.models || {}).length === 0,
  {active: semantic0.value?.active ?? null, models: Object.keys(semantic0.value?.models || {}).length});

  // FAQ catalog: draft -> publish (requires no active trial/bridge).
  const faqRead = await call('v561_confirmed_faq_catalog', {request: {action: 'read'}});
  must(faqRead.ok, 'faq read: ' + faqRead.error);
  check('faq.initial', faqRead.value.edit_version === 0 && faqRead.value.published_revision === null
    && faqRead.value.has_draft === false && faqRead.value.entries.length === 0, faqRead.value);
  const faqSave = await call('v561_confirmed_faq_catalog', {request: {action: 'save', expected: 0, entries: FAQ_ENTRIES}});
  must(faqSave.ok, 'faq save: ' + faqSave.error);
  check('faq.draft_saved', faqSave.value.edit_version === 1 && faqSave.value.published_revision === null
    && faqSave.value.has_draft === true && faqSave.value.entries.length === 2, faqSave.value);
  const faqPublish = await call('v561_confirmed_faq_catalog', {request: {action: 'publish', expected: 1}});
  must(faqPublish.ok, 'faq publish: ' + faqPublish.error);
  check('faq.published_rev1', faqPublish.value.edit_version === 2 && faqPublish.value.published_revision === 1
    && faqPublish.value.has_draft === false && faqPublish.value.entries.length === 2, faqPublish.value);
  family.faq = {entries: FAQ_ENTRIES, editVersion: faqPublish.value.edit_version, publishedRevision: faqPublish.value.published_revision};

  // Conversation prefs validation + revision flow before entering the trial.
  const badPrefs = [
    ['persona_too_long', {...PREFS_DRAFT, persona: '字'.repeat(241)}],
    ['rules_too_long', {...PREFS_DRAFT, rules: '字'.repeat(481)}],
    ['blocked_words_too_many', {...PREFS_DRAFT, blocked_words: Array.from({length: 65}, (_, i) => `词${i}`)}],
    ['max_chars_too_small', {...PREFS_DRAFT, max_reply_chars: 15}],
    ['refusal_too_long', {...PREFS_DRAFT, refusal: '字'.repeat(97)}],
  ];
  for (const [label, prefs] of badPrefs) {
    const res = await inboxRaw('configure_conversation', {conversationPreferences: prefs, expectedRevision: 0});
    check(`prefs.reject_${label}`, !res.ok && res.error === 'CONVERSATION_PREFS_INVALID', detailOf(res));
  }
  const noRev = await inboxRaw('configure_conversation', {conversationPreferences: PREFS_DRAFT});
  check('prefs.reject_missing_revision', !noRev.ok && noRev.error === 'POLICY_REVISION_REQUIRED', detailOf(noRev));
  const staleRev = await inboxRaw('configure_conversation', {conversationPreferences: PREFS_DRAFT, expectedRevision: 1});
  check('prefs.reject_stale_revision', !staleRev.ok && staleRev.error === 'POLICY_REVISION_STALE', detailOf(staleRev));
  const prefsOk = await inboxOk('configure_conversation', {conversationPreferences: PREFS_DRAFT, expectedRevision: 0});
  check('prefs.saved_rev1', prefsOk.conversation_revision === 1 && same(prefsOk.conversation_preferences, PREFS_SAVED),
    {revision: prefsOk.conversation_revision, prefs: prefsOk.conversation_preferences});
  family.prefs = {saved: prefsOk.conversation_preferences, revision: prefsOk.conversation_revision};

  // Point the bridge at a loopback HTTP port while no bridge/trial is active.
  httpPort = await freePort();
  const httpUrl = `http://127.0.0.1:${httpPort}`;
  family.httpUrl = httpUrl;
  const addr = await inboxRaw('configure_address', {address: httpUrl});
  check('address.configured_http', addr.ok && addr.value?.address === httpUrl && addr.value?.listening === false,
    addr.ok ? {address: addr.value.address, listening: addr.value.listening} : detailOf(addr));
  must(addr.ok, 'configure_address: ' + addr.error);

  // No trial is open yet.
  const closed0 = await trialStatus(0);
  check('closed.status_before_enter', !closed0.ok && closed0.error === 'TRIAL_CLOSED', detailOf(closed0));
  const closedCtl = await trialControl(0, 'ask', {request: 1, text: 'A款有什么规格'});
  check('closed.control_before_enter', !closedCtl.ok && closedCtl.error === 'TRIAL_CLOSED', detailOf(closedCtl));

  // ------------------------------------------------------------ phase A
  const enter = await call('v561_trial_enter', {});
  must(enter.ok, 'v561_trial_enter: ' + enter.error);
  epoch = enter.value;
  check('enter.epoch', epoch === 1, {epoch});
  const idle0 = await pollTrial(epoch, () => true, {timeout: 3000, interval: 100});
  snap('trial_entered', idle0.event);
  check('enter.idle_event', idle0.matched && idle0.event && idle0.event.busy === false
    && idle0.event.kind === 'IDLE' && idle0.event.version === 1, idle0.event);

  // Mutual exclusion while the trial is open.
  const mutex = [];
  for (const [action, extra, expected] of [
    ['start_voice', {}, 'TRIAL_ACTIVE'],
    ['start', {}, 'TRIAL_ACTIVE'],
    ['start_chat', {}, 'TRIAL_ACTIVE'],
    // EnableSmart / EnableAutoSpeak share one guard (`trial.opened || !voice_mode || !bridge running`)
    // and report BRIDGE_DISABLED for all of them.
    ['enable_smart', {}, 'BRIDGE_DISABLED'],
    ['enable_auto_speak', {}, 'BRIDGE_DISABLED'],
    ['enable_auto_welcome', {}, 'GIFT_AUTO_UNAVAILABLE'],
    ['preview', {id: 1}, 'TRIAL_ACTIVE'],
    ['confirm', {id: 1}, 'TRIAL_ACTIVE'],
    ['configure_address', {address: 'http://127.0.0.1:18796'}, 'BRIDGE_ADDRESS_ACTIVE'],
  ]) {
    const res = await inboxRaw(action, extra);
    mutex.push({action, ok: res.ok, error: res.ok ? null : res.error});
    check(`mutex.${action}_blocked`, !res.ok && res.error === expected, {got: res.ok ? 'ok' : res.error, expected});
  }
  const statusInTrial = await inboxRaw('status');
  check('mutex.status_allowed', statusInTrial.ok && statusInTrial.value.listening === false
    && statusInTrial.value.address === httpUrl && statusInTrial.value.voice_mode === false
    && same(statusInTrial.value.conversation_preferences, PREFS_SAVED),
  statusInTrial.ok ? {listening: statusInTrial.value.listening, address: statusInTrial.value.address} : detailOf(statusInTrial));
  const beginAudio = await call('v561_live_begin_audio', {text: '彩排中不应开始讲稿'});
  check('mutex.live_begin_audio_blocked', !beginAudio.ok && beginAudio.error === 'TRIAL_ACTIVE', detailOf(beginAudio));
  const beginLibrary = await call('v561_live_begin_library', {});
  // `begin_program_live` resolves a program candidate from the narrative library
  // before the narration slot checks `trial.opened`; the isolated root has no
  // authorized reference, so the precondition masks the trial guard.
  check('mutex.live_begin_library_blocked', !beginLibrary.ok
    && ['NARRATIVE_REFERENCE_UNAVAILABLE', 'TRIAL_ACTIVE'].includes(beginLibrary.error), detailOf(beginLibrary));
  const publishTrial = await call('v561_confirmed_faq_catalog', {request: {action: 'publish', expected: 2}});
  check('mutex.faq_publish_blocked', !publishTrial.ok && publishTrial.error === 'FAQ_PUBLISH_ACTIVE', detailOf(publishTrial));
  family.mutex = mutex;

  // `configure_conversation` / `configure_gifts` have no trial guard in the
  // host (they persist a revision without touching in-flight playback).
  const trialRev = await inboxRaw('configure_conversation', {
    conversationPreferences: {...PREFS_SAVED, mode: 'mixed', persona: '彩排中修改'},
    expectedRevision: 1,
  });
  check('mutex.configure_conversation_allowed_in_trial', trialRev.ok && trialRev.value?.conversation_revision === 2
    && trialRev.value?.conversation_preferences?.persona === '彩排中修改',
  trialRev.ok ? {revision: trialRev.value.conversation_revision, persona: trialRev.value.conversation_preferences?.persona} : detailOf(trialRev));
  const giftRev = await inboxRaw('configure_gifts', {
    giftPolicy: {
      priority_gifts: [], ordinary: '谢谢{昵称}送来的{礼物}！', priority: '{昵称}，谢谢你送来的{礼物}，这份支持我收到了！',
      merge_secs: 1, merged: '谢谢大家送来的{礼物}，共{数量}份！', welcome: '欢迎{昵称}进入直播间！', welcome_secs: 1,
      follow: '感谢{昵称}的关注！', follow_secs: 1, like: '谢谢大家的点赞，已经{数量}个啦，喜欢就点个关注！', like_min: 2, like_secs: 2,
    },
    expectedRevision: 0,
  });
  check('mutex.configure_gifts_allowed_in_trial', giftRev.ok && giftRev.value?.gift_revision === 1,
    giftRev.ok ? {revision: giftRev.value.gift_revision} : detailOf(giftRev));

  // ask / displayed pure logic (fixed practice catalog).
  const askBad0 = await trialControl(epoch, 'ask', {request: 0, text: 'A款有什么规格'});
  check('ask.request_zero_busy', !askBad0.ok && askBad0.error === 'BUSY', detailOf(askBad0));
  const ask1 = await trialControl(epoch, 'ask', {request: 1, text: 'A款有什么规格？'});
  check('ask.spec_answer', ask1.ok && typeof ask1.value === 'string' && ask1.value.includes('500 毫升'), detailOf(ask1));
  const askDup = await trialControl(epoch, 'ask', {request: 1, text: '重复请求号'});
  check('ask.duplicate_request_busy', !askDup.ok && askDup.error === 'BUSY', detailOf(askDup));
  const disp1 = await trialControl(epoch, 'displayed', {request: 1});
  check('ask.displayed_binds_context', disp1.ok && disp1.value === '', detailOf(disp1));
  const disp1Again = await trialControl(epoch, 'displayed', {request: 1});
  check('ask.displayed_twice_stale', !disp1Again.ok && disp1Again.error === 'TRIAL_STALE', detailOf(disp1Again));
  const ask2 = await trialControl(epoch, 'ask', {request: 2, text: '它能放洗碗机吗？'});
  check('ask.context_follow_up', ask2.ok && typeof ask2.value === 'string' && ask2.value.includes('沿用已显示的 A 款上下文'), detailOf(ask2));
  const askPending = await trialControl(epoch, 'ask', {request: 3, text: '运费多少？'});
  check('ask.pending_blocks_next', !askPending.ok && askPending.error === 'BUSY', detailOf(askPending));
  const disp2 = await trialControl(epoch, 'displayed', {request: 2});
  check('ask.displayed_second', disp2.ok, detailOf(disp2));
  const ask3 = await trialControl(epoch, 'ask', {request: 3, text: '运费多少？'});
  check('ask.handoff_answer', ask3.ok && typeof ask3.value === 'string' && ask3.value.includes('转人工'), detailOf(ask3));
  const disp3 = await trialControl(epoch, 'displayed', {request: 3});
  check('ask.displayed_third', disp3.ok, detailOf(disp3));
  const askEmpty = await trialControl(epoch, 'ask', {request: 4, text: ''});
  check('ask.empty_text_invalid', !askEmpty.ok && askEmpty.error === 'TEXT_INVALID', detailOf(askEmpty));
  const askLong = await trialControl(epoch, 'ask', {request: 4, text: 'x'.repeat(1025)});
  check('ask.too_long_invalid', !askLong.ok && askLong.error === 'TEXT_INVALID', detailOf(askLong));
  const askNoText = await trialControl(epoch, 'ask', {request: 4});
  check('ask.missing_text_invalid', !askNoText.ok && askNoText.error === 'TEXT_INVALID', detailOf(askNoText));
  const askNoRequest = await trialControl(epoch, 'ask', {text: 'A款有什么规格'});
  check('ask.missing_request_invalid', !askNoRequest.ok && askNoRequest.error === 'TEXT_INVALID', detailOf(askNoRequest));
  const dispStale = await trialControl(epoch, 'displayed', {request: 99});
  check('ask.displayed_unknown_request_stale', !dispStale.ok && dispStale.error === 'TRIAL_STALE', detailOf(dispStale));
  const dispNoReq = await trialControl(epoch, 'displayed', {});
  check('ask.displayed_missing_request_invalid', !dispNoReq.ok && dispNoReq.error === 'TEXT_INVALID', detailOf(dispNoReq));
  const unknownAction = await trialControl(epoch, 'bogus');
  check('ask.unknown_action_invalid', !unknownAction.ok && unknownAction.error === 'ARGUMENTS_INVALID', detailOf(unknownAction));
  const staleEpoch = await trialControl(0, 'ask', {request: 1, text: 'A款有什么规格'});
  check('ask.old_epoch_closed', !staleEpoch.ok && staleEpoch.error === 'TRIAL_CLOSED', detailOf(staleEpoch));
  const futureEpoch = await trialStatus(epoch + 1);
  check('ask.future_epoch_closed', !futureEpoch.ok && futureEpoch.error === 'TRIAL_CLOSED', detailOf(futureEpoch));

  // ------------------------------------------------------------ phase B
  // preview_faq / confirm_faq / speak / speak_faq + real TTS playback.
  const pvEmpty = await trialControl(epoch, 'preview_faq', {text: ''});
  check('preview.empty_text_invalid', !pvEmpty.ok && pvEmpty.error === 'TEXT_INVALID', detailOf(pvEmpty));
  const pvLongPerson = await trialControl(epoch, 'preview_faq', {text: '有什么节目', participant: '字'.repeat(65)});
  check('preview.participant_invalid', !pvLongPerson.ok && pvLongPerson.error === 'FAQ_PARTICIPANT_INVALID', detailOf(pvLongPerson));
  const pvMiss = await trialControl(epoch, 'preview_faq', {text: '火星天气'});
  check('preview.no_match', !pvMiss.ok && pvMiss.error === 'FAQ_NO_MATCH', detailOf(pvMiss));
  const pv1 = await trialControl(epoch, 'preview_faq', {text: '有什么节目？'});
  const c1 = parsed(pv1);
  check('preview.exact_faq', !!c1 && c1.source === 'manual' && c1.revision === 1 && c1.answer === ANSWER_PROGRAM
    && typeof c1.id === 'number', c1 ?? detailOf(pv1));
  must(!!c1, 'preview_faq did not return a candidate: ' + JSON.stringify(pv1));
  const pv2 = await trialControl(epoch, 'preview_faq', {text: '有什么节目'});
  const c2 = parsed(pv2);
  check('preview.new_candidate_replaces_old', !!c2 && c2.id === c1.id + 1 && c2.answer === ANSWER_PROGRAM, c2 ?? detailOf(pv2));
  must(!!c2, 'second preview_faq did not return a candidate: ' + JSON.stringify(pv2));
  const confirmOld = await trialControl(epoch, 'confirm_faq', {request: c1.id});
  check('confirm.old_candidate_stale', !confirmOld.ok && confirmOld.error === 'TRIAL_STALE', detailOf(confirmOld));
  const confirmNoReq = await trialControl(epoch, 'confirm_faq', {});
  check('confirm.missing_request_stale', !confirmNoReq.ok && confirmNoReq.error === 'TRIAL_STALE', detailOf(confirmNoReq));
  const confirm2 = await trialControl(epoch, 'confirm_faq', {request: c2.id});
  check('confirm.starts_playback', confirm2.ok, detailOf(confirm2));
  must(confirm2.ok, 'confirm_faq: ' + confirm2.error);
  const busyPreview = await trialControl(epoch, 'preview_faq', {text: '有什么节目'});
  check('confirm.busy_while_playing', !busyPreview.ok && busyPreview.error === 'BUSY', detailOf(busyPreview));
  const faqPlay = await pollTrial(epoch, isTerminal, {timeout: 20000});
  snap('faq_play', faqPlay);
  check('confirm.completed_playback', faqPlay.matched && isComplete(faqPlay.event)
    && faqPlay.event.requestSequence === 1 && faqPlay.event.configSelected === true,
  {event: faqPlay.event, samples: faqPlay.samples.length});
  check('confirm.completed_stages', faqPlay.samples.some(s => s.event.kind === 'STARTING')
    && faqPlay.samples.some(s => s.event.kind === 'RUNNING'),
  faqPlay.samples.map(s => `${s.event.kind}/${s.event.code}`));
  playResults.faq = faqPlay.event;

  const speak = await trialControl(epoch, 'speak', {text: '彩排随机朗读：今天风很大，记得关窗。'});
  check('speak.starts', speak.ok, detailOf(speak));
  must(speak.ok, 'speak: ' + speak.error);
  const speakPlay = await pollTrial(epoch, isTerminal, {timeout: 20000});
  snap('speak_play', speakPlay);
  check('speak.completed_playback', speakPlay.matched && isComplete(speakPlay.event), {event: speakPlay.event});
  playResults.speak = speakPlay.event;
  const speakEmpty = await trialControl(epoch, 'speak', {text: '   '});
  check('speak.empty_text_invalid', !speakEmpty.ok && speakEmpty.error === 'TEXT_INVALID', detailOf(speakEmpty));
  const speakLong = await trialControl(epoch, 'speak', {text: '字'.repeat(1025)});
  check('speak.too_long_invalid', !speakLong.ok && speakLong.error === 'TEXT_INVALID', detailOf(speakLong));
  const speakNoText = await trialControl(epoch, 'speak', {});
  check('speak.missing_text_invalid', !speakNoText.ok && speakNoText.error === 'TEXT_INVALID', detailOf(speakNoText));

  const speakFaqMiss = await trialControl(epoch, 'speak_faq', {text: '火星天气'});
  check('speak_faq.no_match', !speakFaqMiss.ok && speakFaqMiss.error === 'FAQ_NO_MATCH', detailOf(speakFaqMiss));
  const speakFaq = await trialControl(epoch, 'speak_faq', {text: '有什么节目'});
  check('speak_faq.starts', speakFaq.ok, detailOf(speakFaq));
  must(speakFaq.ok, 'speak_faq: ' + speakFaq.error);
  const speakFaqPlay = await pollTrial(epoch, isTerminal, {timeout: 20000});
  check('speak_faq.completed_playback', speakFaqPlay.matched && isComplete(speakFaqPlay.event), {event: speakFaqPlay.event});
  playResults.speakFaq = speakFaqPlay.event;

  // Follow-up context requires a complete playback with a non-empty participant.
  const pvA = await trialControl(epoch, 'preview_faq', {text: 'A款规格', participant: '彩排观众'});
  const cA = parsed(pvA);
  check('followup.seed_preview', !!cA && cA.answer === ANSWER_SPEC && cA.revision === 1, cA ?? detailOf(pvA));
  must(!!cA, 'preview_faq A款规格: ' + JSON.stringify(pvA));
  const confirmA = await trialControl(epoch, 'confirm_faq', {request: cA.id});
  must(confirmA.ok, 'confirm_faq A款规格: ' + confirmA.error);
  const playA = await pollTrial(epoch, isTerminal, {timeout: 20000});
  check('followup.seed_completed', playA.matched && isComplete(playA.event), {event: playA.event});
  playResults.followUpSeed = playA.event;
  const pvFollow = await trialControl(epoch, 'preview_faq', {text: '它能放洗碗机吗', participant: '彩排观众'});
  const cFollow = parsed(pvFollow);
  check('followup.same_participant_answers', !!cFollow && cFollow.answer === ANSWER_SPEC, cFollow ?? detailOf(pvFollow));
  const pvStranger = await trialControl(epoch, 'preview_faq', {text: '它能放洗碗机吗', participant: '陌生观众'});
  check('followup.other_participant_clarify', !pvStranger.ok && pvStranger.error === 'FAQ_CLARIFY', detailOf(pvStranger));
  const pvAnon = await trialControl(epoch, 'preview_faq', {text: '它能放洗碗机吗'});
  check('followup.empty_participant_clarify', !pvAnon.ok && pvAnon.error === 'FAQ_CLARIFY', detailOf(pvAnon));

  const semantic = await call('v561_trial_semantic', {epoch, question: '有什么节目'});
  check('semantic.llm_not_configured', !semantic.ok && semantic.error === 'LLM_NOT_CONFIGURED', detailOf(semantic));
  const semanticEmpty = await call('v561_trial_semantic', {epoch, question: ' '});
  check('semantic.empty_question_invalid', !semanticEmpty.ok && semanticEmpty.error === 'TEXT_INVALID', detailOf(semanticEmpty));

  // ------------------------------------------------------------ phase C
  // Bridge inside the trial: HTTP listener on the configured loopback port.
  const bStatus0 = await trialControl(epoch, 'bridge_status');
  const b0 = parsed(bStatus0);
  check('bridge.initially_stopped', !!b0 && b0.running === false && (b0.comments || []).length === 0 && b0.address === httpUrl,
    b0 ?? detailOf(bStatus0));
  const bStop0 = await trialControl(epoch, 'bridge_stop');
  check('bridge.stop_when_stopped_ok', bStop0.ok, detailOf(bStop0));
  const bStart = await trialControl(epoch, 'bridge_start');
  check('bridge.started', bStart.ok, detailOf(bStart));
  must(bStart.ok, 'bridge_start: ' + bStart.error);
  const bStatus1 = parsed(await trialControl(epoch, 'bridge_status'));
  check('bridge.running_http_address', !!bStatus1 && bStatus1.running === true && bStatus1.address === httpUrl,
    bStatus1 ?? null);
  const post1 = await httpPost(chat('有什么节目？'));
  check('bridge.http_comment_queued', okQueued(post1), {status: post1.status, json: post1.json});
  const got1 = await waitBridgeComment(epoch, c => c.content === '有什么节目？' && c.nick === '彩排观众甲');
  const comment1 = got1.comment;
  check('bridge.comment_visible', got1.matched && !!comment1 && typeof comment1.id === 'number'
    && comment1.nick === '彩排观众甲', comment1 ?? got1.value);
  must(!!comment1, 'bridge comment not visible: ' + JSON.stringify(got1.value));
  const bp1 = await trialControl(epoch, 'bridge_preview', {request: comment1.id});
  const bc1 = parsed(bp1);
  check('bridge.preview_exact_faq', !!bc1 && bc1.source === 'danmaku' && bc1.decision === 'exact_faq'
    && bc1.revision === 1 && bc1.answer === ANSWER_PROGRAM && typeof bc1.id === 'number', bc1 ?? detailOf(bp1));
  must(!!bc1, 'bridge_preview exact: ' + JSON.stringify(bp1));
  const bc2 = await trialControl(epoch, 'confirm_faq', {request: bc1.id});
  check('bridge.confirm_starts', bc2.ok, detailOf(bc2));
  must(bc2.ok, 'confirm_faq bridge: ' + bc2.error);
  const bridgePlay = await pollTrial(epoch, isTerminal, {timeout: 20000});
  check('bridge.confirm_completed', bridgePlay.matched && isComplete(bridgePlay.event), {event: bridgePlay.event});
  playResults.bridge = bridgePlay.event;
  // The complete played bridge reply is remembered for 30 s: a second identical
  // exact-FAQ preview must be refused as BRIDGE_REPLY_RECENT.
  const post2 = await httpPost(chat('有什么节目？', {uid: 't-2', nick: '彩排观众乙'}));
  check('bridge.http_second_queued', okQueued(post2), {status: post2.status, json: post2.json});
  const got2 = await waitBridgeComment(epoch, c => c.nick === '彩排观众乙');
  const comment2 = got2.comment;
  must(!!comment2, 'second bridge comment not visible: ' + JSON.stringify(got2.value));
  const bp2 = await trialControl(epoch, 'bridge_preview', {request: comment2.id});
  check('bridge.repeat_reply_recent', !bp2.ok && bp2.error === 'BRIDGE_REPLY_RECENT', detailOf(bp2));
  // Unknown question falls through to the semantic branch, which has no active
  // text model in the isolated root.
  const post3 = await httpPost(chat('火星天气怎么样', {uid: 't-3', nick: '彩排观众丙'}));
  check('bridge.http_unknown_queued', okQueued(post3), {status: post3.status, json: post3.json});
  const got3 = await waitBridgeComment(epoch, c => c.nick === '彩排观众丙');
  const comment3 = got3.comment;
  must(!!comment3, 'third bridge comment not visible: ' + JSON.stringify(got3.value));
  const bp3 = await trialControl(epoch, 'bridge_preview', {request: comment3.id});
  check('bridge.semantic_llm_not_configured', !bp3.ok && bp3.error === 'LLM_NOT_CONFIGURED', detailOf(bp3));
  // The failed semantic preview already consumed its pending comment.
  const bpConsumed = await trialControl(epoch, 'bridge_preview', {request: comment3.id});
  check('bridge.consumed_comment_stale', !bpConsumed.ok && bpConsumed.error === 'BRIDGE_COMMENT_STALE', detailOf(bpConsumed));
  // A pending comment that outlives the 30 s bridge TTL is pruned by take().
  const post4 = await httpPost(chat('过期的问题？', {uid: 't-4', nick: '彩排观众丁'}));
  check('bridge.http_expiring_queued', okQueued(post4), {status: post4.status, json: post4.json});
  const got4 = await waitBridgeComment(epoch, c => c.nick === '彩排观众丁');
  must(!!got4.matched, 'fourth bridge comment not visible: ' + JSON.stringify(got4.value));
  const expireAt = now();

  // ------------------------------------------------------------ phase D
  // Safety cancellation while a real playback is running (same epoch stays open).
  const longLine = '这是一段用于验证彩排中静音打断的长句，'.repeat(8);
  const muteSpeak = await trialControl(epoch, 'speak', {text: longLine});
  check('cancel.mute_speak_starts', muteSpeak.ok, detailOf(muteSpeak));
  must(muteSpeak.ok, 'long speak: ' + muteSpeak.error);
  const running = await pollTrial(epoch, e => e.busy === true && e.kind === 'RUNNING', {timeout: 12000, interval: 80});
  check('cancel.running_before_mute', running.matched, {event: running.event, samples: running.samples.length});
  const mute = await trialControl(epoch, 'mute');
  check('cancel.mute_ok', mute.ok, detailOf(mute));
  const cancelled = await pollTrial(epoch, isTerminal, {timeout: 12000});
  check('cancel.mute_cancels_playback', cancelled.matched && cancelled.event.kind === 'CANCELLED'
    && cancelled.event.code === 'SOFTWARE_STOPPED' && cancelled.event.busy === false,
  {event: cancelled.event, samples: cancelled.samples.map(s => `${s.event.kind}/${s.event.code}`)});
  playResults.muteCancel = cancelled.event;
  const bAfterMute = parsed(await trialControl(epoch, 'bridge_status'));
  check('cancel.mute_clears_bridge', !!bAfterMute && bAfterMute.running === false, bAfterMute);
  const stillOpen = await trialStatus(epoch);
  check('cancel.mute_keeps_trial_open', stillOpen.ok, stillOpen.ok ? undefined : detailOf(stillOpen));

  // Same with `stop` during playback.
  const stopSpeak = await trialControl(epoch, 'speak', {text: longLine});
  check('cancel.stop_speak_starts', stopSpeak.ok, detailOf(stopSpeak));
  must(stopSpeak.ok, 'second long speak: ' + stopSpeak.error);
  const running2 = await pollTrial(epoch, e => e.busy === true && e.kind === 'RUNNING', {timeout: 12000, interval: 80});
  check('cancel.running_before_stop', running2.matched, {event: running2.event});
  const stopCtl = await trialControl(epoch, 'stop');
  check('cancel.stop_ok', stopCtl.ok, detailOf(stopCtl));
  const cancelled2 = await pollTrial(epoch, isTerminal, {timeout: 12000});
  check('cancel.stop_cancels_playback', cancelled2.matched && cancelled2.event.kind === 'CANCELLED'
    && cancelled2.event.busy === false, {event: cancelled2.event});
  playResults.stopCancel = cancelled2.event;

  // Bridge must be restarted for the remaining bridge assertions.
  const bRestart = await trialControl(epoch, 'bridge_start');
  check('bridge.restart_ok', bRestart.ok, detailOf(bRestart));
  must(bRestart.ok, 'bridge restart: ' + bRestart.error);
  const post5 = await httpPost(chat('过期的问题？', {uid: 't-5', nick: '彩排观众戊'}));
  check('bridge.http_expiring2_queued', okQueued(post5), {status: post5.status, json: post5.json});
  const got5 = await waitBridgeComment(epoch, c => c.nick === '彩排观众戊');
  const comment5 = got5.comment;
  must(!!comment5, 'fifth bridge comment not visible: ' + JSON.stringify(got5.value));
  const remaining = 31500 - (now() - expireAt);
  if (remaining > 0) await sleep(remaining);
  const bpExpired = await trialControl(epoch, 'bridge_preview', {request: comment5.id});
  check('bridge.expired_comment_stale', !bpExpired.ok && bpExpired.error === 'BRIDGE_COMMENT_STALE', detailOf(bpExpired));
  const bpOld = await trialControl(epoch, 'bridge_preview', {request: comment1.id});
  check('bridge.consumed_original_stale', !bpOld.ok && bpOld.error === 'BRIDGE_COMMENT_STALE', detailOf(bpOld));
  const bStop = await trialControl(epoch, 'bridge_stop');
  check('bridge.stop_ok', bStop.ok, detailOf(bStop));
  const bAfterStop = parsed(await trialControl(epoch, 'bridge_status'));
  check('bridge.stopped_status', !!bAfterStop && bAfterStop.running === false && (bAfterStop.comments || []).length === 0,
    bAfterStop);
  const bpNoBridge = await trialControl(epoch, 'bridge_preview', {request: comment5.id});
  check('bridge.preview_without_bridge_disabled', !bpNoBridge.ok && bpNoBridge.error === 'BRIDGE_DISABLED', detailOf(bpNoBridge));

  // ------------------------------------------------------------ phase E
  const leave = await trialControl(epoch, 'leave');
  check('leave.ok', leave.ok, detailOf(leave));
  must(leave.ok, 'leave: ' + leave.error);
  const statusAfterLeave = await trialStatus(epoch);
  check('leave.status_closed', !statusAfterLeave.ok && statusAfterLeave.error === 'TRIAL_CLOSED', detailOf(statusAfterLeave));
  const ctlAfterLeave = await trialControl(epoch, 'speak', {text: '彩排结束后不应开始'});
  check('leave.control_closed', !ctlAfterLeave.ok && ctlAfterLeave.error === 'TRIAL_CLOSED', detailOf(ctlAfterLeave));
  const afterLeave = await inboxOk('status');
  snap('after_leave', afterLeave);
  check('leave.inbox_clean', afterLeave.listening === false && afterLeave.comments.length === 0
    && afterLeave.review === null && afterLeave.address === httpUrl && afterLeave.voice_mode === false,
  {listening: afterLeave.listening, address: afterLeave.address, rows: afterLeave.comments.length});
  check('leave.prefs_persisted', afterLeave.conversation_revision === 2
    && afterLeave.conversation_preferences?.persona === '彩排中修改'
    && afterLeave.gift_revision === 1,
  {revision: afterLeave.conversation_revision, persona: afterLeave.conversation_preferences?.persona, gift: afterLeave.gift_revision});

  // Second trial: fresh epoch, context reset, then clean exit.
  const enter2 = await call('v561_trial_enter', {});
  must(enter2.ok, 'second v561_trial_enter: ' + enter2.error);
  secondEpoch = enter2.value;
  check('second.epoch_increments', secondEpoch === epoch + 1, {first: epoch, second: secondEpoch});
  // `Trial::enter` keeps the previous audition controller, whose view is still
  // the terminal CANCELLED frame from phase D until a new speak replaces it.
  const afterEnter2 = await pollTrial(secondEpoch, e => e.busy === false && TERMINAL.has(e.kind), {timeout: 3000, interval: 100});
  check('second.status_after_enter', afterEnter2.matched && afterEnter2.event.kind === 'CANCELLED'
    && afterEnter2.event.code === 'SOFTWARE_STOPPED', {event: afterEnter2.event});
  const askReset = await trialControl(secondEpoch, 'ask', {request: 1, text: '它能放洗碗机吗？'});
  check('second.context_reset', askReset.ok && typeof askReset.value === 'string' && askReset.value.includes('澄清'), detailOf(askReset));
  const dispReset = await trialControl(secondEpoch, 'displayed', {request: 1});
  check('second.displayed', dispReset.ok, detailOf(dispReset));
  const askA2 = await trialControl(secondEpoch, 'ask', {request: 2, text: 'A 款有什么规格'});
  check('second.spec_answer', askA2.ok && typeof askA2.value === 'string' && askA2.value.includes('500 毫升'), detailOf(askA2));
  const dispA2 = await trialControl(secondEpoch, 'displayed', {request: 2});
  check('second.displayed_spec', dispA2.ok, detailOf(dispA2));
  const askI2 = await trialControl(secondEpoch, 'ask', {request: 3, text: '它能放洗碗机吗？'});
  check('second.context_follow_up', askI2.ok && typeof askI2.value === 'string' && askI2.value.includes('沿用已显示的 A 款上下文'), detailOf(askI2));
  const oldEpochCtl = await trialControl(epoch, 'ask', {request: 9, text: 'A款有什么规格'});
  check('second.old_epoch_rejected', !oldEpochCtl.ok && oldEpochCtl.error === 'TRIAL_CLOSED', detailOf(oldEpochCtl));
  const leave2 = await trialControl(secondEpoch, 'leave');
  check('second.leave_ok', leave2.ok, detailOf(leave2));
  const closed2 = await trialStatus(secondEpoch);
  check('second.closed', !closed2.ok && closed2.error === 'TRIAL_CLOSED', detailOf(closed2));

  // After the trial the live inbox is usable again on the configured HTTP address.
  const restart = await inboxRaw('start_voice');
  check('final.live_inbox_usable_after_trial', restart.ok && restart.value?.listening === true
    && restart.value?.direct === false && restart.value?.address === httpUrl,
  restart.ok ? {listening: restart.value.listening, direct: restart.value.direct, address: restart.value.address} : detailOf(restart));
  const stopLive = await call('v561_live_stop', {});
  check('final.live_stop_ok', stopLive.ok, detailOf(stopLive));
} catch (error) {
  family.error = String(error?.stack || error);
  console.error('ERROR: ' + family.error);
} finally {
  if (host) {
    try {
      await call('v561_trial_control', {epoch: epoch || 0, action: 'leave'}).catch(() => {});
    } catch {}
    await killHost(host);
    family.exit = host.exitInfo;
  }
}

family.finishedAt = now();
family.elapsedMs = family.finishedAt - family.startedAt;
const failed = checks.filter(c => !c.passed).map(c => c.name);
if (fs.existsSync(exe)) {
  family.exeSha256 = crypto.createHash('sha256').update(fs.readFileSync(exe)).digest('hex');
}
const stderrPath = path.join(out, 'exe.stderr.log');
const stderrText = fs.existsSync(stderrPath) ? fs.readFileSync(stderrPath, 'utf8') : '';
const traceLines = stderrText.split(/\r?\n/).filter(line => line.startsWith('voice-check '));
const traceCompletions = traceLines.filter(line => /event=\d+ completed=true/.test(line));
family.exports = {
  stderrBytes: Buffer.byteLength(stderrText),
  stderrLines: stderrText.split(/\r?\n/).filter(Boolean).length,
  traceLines: traceLines.length,
  completions: traceCompletions.length,
  completionsText: traceCompletions.map(line => line.slice(0, 160)),
};
const ok = checks.length > 0 && failed.length === 0 && !family.error;
const result = {...family, ok, checks, failed, snapshots, playResults};
fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
console.log(`[p3-trial] ${ok ? 'ok' : 'FAIL'} checks=${checks.length} failed=${failed.length} elapsed=${family.elapsedMs}ms`);
if (family.error) console.error(family.error);
if (failed.length) console.error('failed: ' + failed.join(', '));
process.exitCode = ok ? 0 : 1;
