#!/usr/bin/env node
// V6.1 live-director / live-interaction evidence on the real desktop host.
//
// Starts the real `nai-workbench.exe` against an isolated data root
// and, because no external danmaku collector is running on this machine, hosts
// a local TCP v1 event source on loopback and points the host's subscription
// bridge at it through `NAI_DANMAKU_EVENT_PORT_FILE` (the same port-file
// contract danmaku uses). Everything else is the real host path: real
// `v561_danmaku_bridge` subscription adapter over TCP, real inbox filtering and
// queue limits, real `v561_gift_thanks` policy, real director permit gate, real
// TTS device playback and real `live_safety` / `live_stop` commands.
//
// The injected events are synthetic test lines, not comments from a real live
// room. This script never claims real-platform audience evidence.
//
// Writes <out>/result.json (ok, checks, snapshots, trace, bridge log tail),
// <out>/activity.ndjson and <out>/exe.stderr.log.
//
// Usage:
//   node scripts/check-v561-p3-bridge-real.mjs --out target-windows/tmp/v61-p3-bridge-real
// Options:
//   --out <dir>       evidence dir (recreated fresh; default target-windows/tmp/v61-p3-bridge-real)
//   --exe <path>      desktop exe (default target-windows/build/debug/nai-workbench.exe)
//   --data-root <dir> isolated data root (default <out>/data)
//
// Requires the local TTS service (http://127.0.0.1:8080/health) and
// NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox in environments that need it.
import {spawn, execFileSync} from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import {DatabaseSync} from 'node:sqlite';
import { Cdp, freePort, option, sleep, waitForShell, waitForTarget } from './lib/workbench-harness.mjs';

const args = process.argv.slice(2);
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p3-bridge-real'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-workbench.exe'));
const dataRoot = path.resolve(option('--data-root', path.join(out, 'data')));
const portFile = path.join(out, 'event_port.txt');
const stderrPath = path.join(out, 'exe.stderr.log');
const bridgeLogPath = path.join(dataRoot, 'logs', 'danmaku-bridge.log');
const dbPath = path.join(dataRoot, 'nai.db');
const MEMORY_KEY = 'workbench.chat.viewer_gift_memory';

const now = () => Date.now();
const tsSec = () => now() / 1000;

fs.rmSync(out, {recursive: true, force: true});
fs.mkdirSync(out, {recursive: true});
fs.writeFileSync(stderrPath, '', 'utf8');
const activityPath = path.join(out, 'activity.ndjson');
fs.writeFileSync(activityPath, '', 'utf8');
const family = {version: 1, startedAt: now(), exe, dataRoot, out};

const DEFAULT_GIFT_POLICY = {
  priority_gifts: [],
  ordinary: '谢谢{昵称}送来的{礼物}！',
  priority: '{昵称}，谢谢你送来的{礼物}，这份支持我收到了！',
  merge_secs: 3,
  merged: '谢谢大家送来的{礼物}，共{数量}份！',
  welcome: '欢迎{昵称}进入直播间！',
  welcome_secs: 3,
  follow: '感谢{昵称}的关注！',
  follow_secs: 5,
  like: '谢谢大家的点赞，已经{数量}个啦，喜欢就点个关注！',
  like_min: 20,
  like_secs: 20,
};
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
const STREAM_CAPS = {
  chat: true, gift: true, gift_raw: false, enter: true, follow: true, like: true, subscribe: true, super_chat: true,
};
const FILLER_POLICY = {
  ...DEFAULT_GIFT_POLICY,
  priority_gifts: [],
  merge_secs: 1,
  welcome_secs: 1,
  follow_secs: 1,
  like_min: 2,
  like_secs: 2,
};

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
  if (!passed) console.error(`[FAIL] ${name} :: ${JSON.stringify(detail ?? '').slice(0, 600)}`);
}
function must(condition, message) {
  if (!condition) throw new Error('MUST: ' + message);
}
function snap(name, view) {
  snapshots[name] = view;
  logEvent('snapshot', {name, rows: Array.isArray(view?.comments) ? view.comments.length : 0});
}

function viewerKey(room, uid) {
  return crypto.createHash('sha256').update(`nai:viewer-gift:v1\0douyin\0${room}\0${uid}`, 'utf8').digest('hex');
}
function readSetting(key) {
  const db = new DatabaseSync(dbPath, {readOnly: true});
  try {
    const row = db.prepare('SELECT value_json, updated_at FROM settings WHERE key = ?').get(key);
    if (!row) return null;
    return {raw: row.value_json, parsed: JSON.parse(row.value_json), updated_at: row.updated_at};
  } finally {
    db.close();
  }
}
async function waitSetting(key, pred, timeoutMs = 8000) {
  const deadline = now() + timeoutMs;
  let last = null;
  let lastError = '';
  while (now() < deadline) {
    try {
      last = readSetting(key);
      if (pred(last)) return {matched: true, value: last, lastError};
    } catch (error) {
      lastError = String(error?.message || error);
    }
    await sleep(250);
  }
  return {matched: false, value: last, lastError};
}

// The bridge scans base_port..base_port+10 (8796..8806) after the port file, so
// our loopback sources stay outside that window to keep the port file decisive.
async function pickEventPort(avoid) {
  for (let i = 0; i < 40; i++) {
    const port = await freePort();
    if (port >= 8796 && port <= 8806) continue;
    if (avoid && avoid.includes(port)) continue;
    return port;
  }
  throw new Error('no event port outside the 8796..8806 window');
}

function env(kind, id, options = {}) {
  const envelope = {
    v: 1,
    id,
    ts: options.ts ?? tsSec(),
    platform: options.platform ?? '抖音',
    kind,
  };
  if (options.room !== null) envelope.room = options.room ?? {id: 'roomA', generation: options.generation ?? 1};
  if (options.actor !== null && options.actor !== undefined) envelope.actor = options.actor;
  envelope.data = options.data ?? {};
  if (options.settled !== undefined) envelope.settled = options.settled;
  if (options.body !== undefined) envelope.body = options.body;
  return envelope;
}
const actor = (nick, uid) => ({nick, ...(uid ? {uid} : {})});

class EventServer {
  constructor(name) {
    this.name = name;
    this.server = null;
    this.port = 0;
    this.socket = null;
    this.connections = 0;
    this.closed = 0;
    this.greeting = {room: {id: 'roomA', generation: 1}, live: true, name: '夜航测试间'};
    this.bytesSent = 0;
    this.linesSent = 0;
  }
  async start(port = 0) {
    this.server = net.createServer(socket => {
      this.connections++;
      this.socket = socket;
      socket.setNoDelay(true);
      socket.on('data', () => {});
      socket.on('error', () => {});
      socket.on('close', () => {
        this.closed++;
        if (this.socket === socket) this.socket = null;
      });
      this.write([this.greetEnvelope()]);
    });
    await new Promise((resolve, reject) => {
      this.server.once('error', reject);
      this.server.listen(port, '127.0.0.1', resolve);
    });
    this.port = this.server.address().port;
    return this.port;
  }
  greetEnvelope() {
    return env('LiveStatus', `hello-${this.name}-${this.connections}`, {
      room: {...this.greeting.room},
      data: {live: this.greeting.live, name: this.greeting.name},
      body: '直播中',
    });
  }
  write(items) {
    const socket = this.socket;
    if (!socket) throw new Error(`${this.name}: no active connection`);
    const text = items.map(item => (typeof item === 'string' ? item : JSON.stringify(item))).join('\n') + '\n';
    this.linesSent += items.length;
    this.bytesSent += Buffer.byteLength(text);
    socket.write(text);
  }
  drop() {
    const socket = this.socket;
    this.socket = null;
    if (socket) socket.destroy();
  }
  async stop() {
    this.drop();
    if (this.server) await new Promise(resolve => this.server.close(() => resolve()));
  }
  summary() {
    return {port: this.port, connections: this.connections, closed: this.closed, linesSent: this.linesSent, bytesSent: this.bytesSent};
  }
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

const INVOKE = 'window.__TAURI__.core.invoke';
let cdp = null;

async function call(command, payload, timeoutMs = 45000) {
  const expression = `(async () => { try { const value = await ${INVOKE}(${JSON.stringify(command)}, ${JSON.stringify(payload ?? {})}); return {ok: true, value: value === undefined ? null : value}; } catch (error) { return {ok: false, error: String(error)}; } })()`;
  return await cdp.evaluate(expression, timeoutMs);
}

async function inboxRaw(action, extra = {}, timeoutMs = 45000) {
  const res = await call('live_inbox', {action, ...extra}, timeoutMs);
  logEvent('call', {command: 'live_inbox', action, ok: res.ok, error: res.ok ? null : res.error});
  return res;
}

async function inboxOk(action, extra = {}) {
  const res = await inboxRaw(action, extra);
  must(res.ok, `live_inbox ${action}: ${res.error}`);
  return res.value;
}

async function status() {
  return await inboxOk('status');
}

async function waitInbox(label, predSrc, opts = {}) {
  const timeout = opts.timeout ?? 20000;
  const interval = opts.interval ?? 120;
  const sampleSrc = opts.sample ? `(${opts.sample})` : 'null';
  const expression = `(async () => {
    const invoke = ${INVOKE};
    const pred = (${predSrc});
    const sample = ${sampleSrc};
    const deadline = Date.now() + ${timeout};
    const samples = [];
    let lastSample = '';
    let last = null, lastError = null, polls = 0;
    while (Date.now() < deadline) {
      try {
        last = await invoke('live_inbox', {action: 'status'});
        if (sample) {
          const value = sample(last);
          const key = JSON.stringify(value);
          if (key !== lastSample) {
            lastSample = key;
            samples.push({t: Date.now(), s: value});
            if (samples.length > 300) samples.shift();
          }
        }
        if (pred(last)) return {matched: true, view: last, polls, samples, lastError};
      } catch (error) {
        lastError = String(error);
      }
      polls++;
      await new Promise(resolve => setTimeout(resolve, ${interval}));
    }
    return {matched: false, view: last, polls, samples, lastError};
  })()`;
  const res = await cdp.evaluate(expression, timeout + 20000);
  logEvent('wait', {label, matched: res.matched, polls: res.polls});
  return res;
}

const rowsOf = (view) => (view && Array.isArray(view.comments)) ? view.comments : [];
const rowByContent = (view, content) => rowsOf(view).find(row => row.content === content);
const rowsByContent = (view, content) => rowsOf(view).filter(row => row.content === content);
const rowByDisplay = (view, body, nick) => rowsOf(view).find(row => row.display && row.display.body === body && (nick === undefined || row.display.nick === nick));
const rowByNickKind = (view, nick, kind) => rowsOf(view).find(row => row.nick === nick && row.kind === kind);
const rowsOfKind = (view, kind) => rowsOf(view).filter(row => row.kind === kind);
function stateOf(view, predicate) {
  const row = rowsOf(view).find(predicate);
  return row ? row.state : null;
}
function statsDelta(base, cur) {
  const delta = {};
  for (const key of Object.keys(cur || {})) delta[key] = (cur[key] ?? 0) - ((base && base[key]) ?? 0);
  return delta;
}
function checkStats(label, base, cur, expected) {
  const delta = statsDelta(base, cur);
  for (const [key, value] of Object.entries(expected)) {
    check(`${label}.stats.${key}`, delta[key] === value, {delta: delta[key], expected: value});
  }
}

const SAMPLE_CONN = 'v => ({connected: v.stream_connected, reconnecting: v.stream_reconnecting, connects: v.stream_stats && v.stream_stats.connects, port: v.stream_port})';

async function main() {
  const health = await ttsHealth();
  console.error(`[tts] ${health.ok ? 'ok' : 'FAIL'} ${JSON.stringify(health.detail ?? health.error)}`);
  must(health.ok, 'TTS service not healthy at http://127.0.0.1:8080/health');
  must(fs.existsSync(exe), 'executable missing: ' + exe);

  const s1 = new EventServer('s1');
  const port1 = await s1.start(await pickEventPort([]));
  fs.writeFileSync(portFile, String(port1) + '\n', 'utf8');
  family.eventPort1 = port1;

  const debugPort = await freePort();
  const profileDir = path.join(out, 'webview2-profile');
  fs.mkdirSync(profileDir, {recursive: true});
  const extraArgs = (process.env.NAI_WEBVIEW2_EXTRA_ARGS || '').trim();
  const child = spawn(exe, ['--data-root', dataRoot], {
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      ...process.env,
      NAI_TRACE_VOICE: '1',
      NAI_DANMAKU_EVENT_PORT_FILE: portFile,
      LOCALAPPDATA: profileDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${debugPort}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  if (child.stderr) child.stderr.on('data', chunk => fs.appendFileSync(stderrPath, chunk));
  let exitInfo = null;
  child.on('exit', (code, signal) => { exitInfo = {code, signal}; });
  family.childPid = child.pid;

  try {
    const target = await waitForTarget(debugPort, t => (t.url || '').includes('workbench'), 40000);
    cdp = await Cdp.connect(target.webSocketDebuggerUrl, 20000);
    await waitForShell(cdp, 30000);
    await sleep(600);

    // ---------------------------------------------------------------- phase 0
    // Pre-start state and confirmed FAQ catalog authoring (publishing requires
    // the bridge to be stopped; the catalog is then used by the smart path).
    const v0 = await status();
    snap('initial', v0);
    check('initial.address_default', v0.address === 'http://127.0.0.1:8796', {address: v0.address});
    check('initial.not_listening', v0.listening === false && v0.direct === false, {listening: v0.listening, direct: v0.direct});
    check('initial.no_stream', v0.stream_connected === false && v0.stream_caps === null && v0.stream_stats === null, {connected: v0.stream_connected});
    check('initial.voice_mode_off', v0.voice_mode === false && v0.comments.length === 0, {voice_mode: v0.voice_mode, comments: v0.comments.length});
    check('initial.gift_policy_defaults', same(v0.gift_policy, DEFAULT_GIFT_POLICY), {gift_policy: v0.gift_policy});
    check('initial.conversation_prefs_defaults', same(v0.conversation_preferences, DEFAULT_PREFS), {prefs: v0.conversation_preferences});
    check('initial.revisions_zero', v0.gift_revision === 0 && v0.conversation_revision === 0, {gift: v0.gift_revision, conversation: v0.conversation_revision});

    const faqRead = await call('confirmed_faq_catalog', {request: {action: 'read'}});
    must(faqRead.ok, 'faq read: ' + faqRead.error);
    check('faq.read_empty', faqRead.value.edit_version === 0 && faqRead.value.published_revision === null, faqRead.value);
    const faqSave = await call('confirmed_faq_catalog', {
      request: {
        action: 'save',
        expected: 0,
        entries: [{question: '有什么节目', answer: '今晚有夜航故事。', confirmed: true}],
      },
    });
    must(faqSave.ok, 'faq save: ' + faqSave.error);
    check('faq.save_draft', faqSave.value.edit_version === 1 && faqSave.value.has_draft === true && faqSave.value.published_revision === null, faqSave.value);
    const faqPublish = await call('confirmed_faq_catalog', {request: {action: 'publish', expected: 1}});
    must(faqPublish.ok, 'faq publish: ' + faqPublish.error);
    check('faq.publish_rev1', faqPublish.value.edit_version === 2 && faqPublish.value.published_revision === 1 && faqPublish.value.has_draft === false, faqPublish.value);

    // ---------------------------------------------------------------- phase A
    // Start the real voice-mode inbox; the bridge must adopt the port file
    // endpoint through the subscription adapter.
    const startView = await inboxOk('start_voice');
    check('start.listening_direct', startView.listening === true && startView.direct === true && startView.voice_mode === true, {listening: startView.listening, direct: startView.direct, voice_mode: startView.voice_mode});
    const connected = await waitInbox('bridge connected', `v => v.listening === true && v.stream_connected === true && v.stream_port === ${port1} && v.stream_stats && v.stream_stats.connects >= 1 && v.room_name === '夜航测试间'`, {timeout: 12000, interval: 100, sample: SAMPLE_CONN});
    must(connected.matched, 'bridge did not adopt the port-file endpoint on ' + port1 + ' :: ' + JSON.stringify(connected.view && connected.view.stream_stats));
    const sA = connected.view;
    snap('connected', sA);
    check('bridge.connected', sA.stream_connected === true && sA.stream_reconnecting === false, {connected: sA.stream_connected, reconnecting: sA.stream_reconnecting});
    check('bridge.port_file_endpoint', sA.stream_port === port1 && s1.connections === 1, {stream_port: sA.stream_port, serverConnections: s1.connections});
    check('bridge.caps', same(sA.stream_caps, STREAM_CAPS), sA.stream_caps);
    check('bridge.greeting_room', sA.room_live === true && sA.room_name === '夜航测试间', {live: sA.room_live, name: sA.room_name});
    check('bridge.greeting_stats', sA.stream_stats.connects === 1 && sA.stream_stats.lines === 1 && sA.stream_stats.parsed === 1 && sA.stream_stats.live_updates === 1, sA.stream_stats);
    check('bridge.flags_off', sA.smart_review === false && sA.auto_speak === false && sA.auto_gifts === false && sA.auto_welcome === false && sA.auto_follow === false && sA.auto_like === false, {smart: sA.smart_review});
    check('bridge.safety_clear', sA.muted === false && sA.takeover === false, {muted: sA.muted, takeover: sA.takeover});
    check('bridge.no_rows', sA.comments.length === 0 && sA.review === null && sA.voice === null, {rows: sA.comments.length});

    const publishActive = await call('confirmed_faq_catalog', {request: {action: 'publish', expected: 2}});
    check('faq.publish_blocked_while_live', publishActive.ok === false && publishActive.error === 'FAQ_PUBLISH_ACTIVE', publishActive);

    // ---------------------------------------------------------------- phase B
    // Envelope matrix: routing, filtering, counters and display text.
    const b = sA.stream_stats;
    const base = {...sA.stream_stats};
    const burst = [
      env('Chat', 'm-chat-1', {actor: actor('观众甲', 'u-101'), data: {content: '主播晚上好'}}),
      env('Chat', 'm-chat-1', {actor: actor('观众甲', 'u-101'), data: {content: '重复编号消息'}}),
      env('Chat', 'm-chat-ks', {platform: '快手', actor: actor('外站观众', 'u-102'), data: {content: '别的平台评论'}}),
      env('Gift', 'm-gift-raw', {actor: actor('观众乙', 'u-103'), data: {item: '小心心', count: 3, value: 5}, settled: false}),
      env('Gift', 'm-gift-1', {actor: actor('观众丙', 'u-104'), data: {item: '小心心', count: 2, value: 10}, settled: true}),
      env('Follow', 'm-follow-1', {actor: actor('观众丁', 'u-105')}),
      env('Follow', 'm-follow-2', {actor: actor('观众丁', 'u-105')}),
      env('Like', 'm-like-1', {actor: actor('观众戊', 'u-106'), data: {count: 5}}),
      env('Like', 'm-like-2', {actor: actor('观众戊', 'u-106'), data: {count: 7}}),
      env('EnterRoom', 'm-enter-1', {actor: actor('观众己', 'u-107')}),
      env('EnterRoom', 'm-enter-2', {actor: actor('观众己', 'u-107')}),
      env('Subscribe', 'm-sub-1', {actor: actor('观众庚', 'u-108'), data: {item: '粉丝团', count: 1, price: 1}}),
      env('Chat', 'm-chat-dup', {actor: actor('观众甲', 'u-101'), data: {content: '主播晚上好'}}),
      env('Chat', 'm-bad-kind', {actor: actor('坏类型', 'u-109'), data: {content: '未知类型'}}),
      env('Chat', 'm-bad-v', {actor: actor('坏版本', 'u-110'), data: {content: '坏版本'}}),
      '{"v":1,"id":"m-broken"',
      env('Chat', 'm-chat-2', {actor: actor('新观众', 'u-111'), data: {content: '画面很清楚'}}),
      env('LiveStatus', 'm-ls-2', {data: {live: false, name: '下一场预告'}}),
    ];
    burst[13].kind = 'Bogus';
    burst[14].v = 2;
    s1.write(burst);
    const burstLines = burst.filter(item => typeof item !== 'string').length;
    const matrix = await waitInbox('matrix processed', `v => { const s = v.stream_stats || {}; return (s.lines || 0) >= ${base.lines + burstLines} && (v.comments || []).length >= 13; }`, {timeout: 8000, interval: 100});
    must(matrix.matched, 'matrix burst not processed: ' + JSON.stringify(matrix.view?.stream_stats));
    const vB = matrix.view;
    snap('matrix', vB);
    checkStats('matrix', base, vB.stream_stats, {
      lines: burstLines, parsed: burstLines - 2, connects: 0, parse_errors: 3, duplicate_ids: 1, stale_generation: 0,
      viewer_duplicate: 2, raw_gifts: 1, settled_gifts: 1, dropped: 0, dropped_chat: 0, repeated_chat: 1,
      grouped_chat: 0, displaced_chat: 0, dropped_social: 0, filtered: 1, live_updates: 1,
    });
    check('matrix.room_updated', vB.room_live === false && vB.room_name === '下一场预告', {live: vB.room_live, name: vB.room_name});
    check('matrix.row_count', vB.comments.length === 13, {rows: vB.comments.length});
    const chatRow = rowByContent(vB, '主播晚上好');
    check('matrix.chat_queued', !!chatRow && chatRow.state === 'pending' && chatRow.display?.kind === 'Chat' && chatRow.display?.body === '主播晚上好' && chatRow.display?.nick === '观众甲' && chatRow.display?.uid === 'u-101', chatRow);
    const ksRow = rowByDisplay(vB, '别的平台评论', '外站观众');
    check('matrix.non_douyin_filtered', !!ksRow && ksRow.state === 'received' && ksRow.display?.platform === '快手', ksRow);
    const rawGiftRow = rowByDisplay(vB, '送出 小心心 × 3（5 钻）', '观众乙');
    check('matrix.raw_gift_display_only', !!rawGiftRow && rawGiftRow.state === 'received' && rawGiftRow.kind === undefined, rawGiftRow);
    const giftRow = rowByNickKind(vB, '观众丙', 'gift');
    check('matrix.settled_gift_queued', !!giftRow && giftRow.state === 'received' && giftRow.gift_item === '小心心' && giftRow.gift_num === 2 && giftRow.display?.body === '送出 小心心 × 2（10 钻）', giftRow);
    const followRow = rowByNickKind(vB, '观众丁', 'follow');
    check('matrix.follow_queued', !!followRow && followRow.state === 'received' && followRow.display?.body === '关注了主播', followRow);
    const followDup = rowsOf(vB).filter(row => row.display && row.display.body === '关注了主播' && row.display.nick === '观众丁');
    check('matrix.follow_duplicate_display', followDup.length === 2 && followDup.some(row => !row.kind && row.state === 'received'), {count: followDup.length});
    const likeRow = rowByNickKind(vB, '观众戊', 'like');
    check('matrix.like_row', !!likeRow && likeRow.state === 'received' && likeRow.count === 5 && likeRow.display?.body === '点赞 × 5', likeRow);
    const likeMerged = rowByDisplay(vB, '点赞 × 7', '观众戊');
    check('matrix.like_merged_display', !!likeMerged && likeMerged.state === 'received' && likeMerged.kind === undefined, likeMerged);
    const joinRow = rowByNickKind(vB, '观众己', 'join');
    check('matrix.join_row', !!joinRow && joinRow.state === 'received' && joinRow.display?.body === '进入直播间', joinRow);
    const enterDup = rowsOf(vB).filter(row => row.display && row.display.body === '进入直播间' && row.display.nick === '观众己');
    check('matrix.join_duplicate_display', enterDup.length === 2, {count: enterDup.length});
    const subRow = rowByDisplay(vB, '开通 粉丝团 × 1', '观众庚');
    check('matrix.subscribe_display', !!subRow && subRow.state === 'received', subRow);
    const repeatRow = rowsOf(vB).find(row => row.state === 'chat_repeat');
    check('matrix.chat_repeat_row', !!repeatRow && repeatRow.display?.body === '主播晚上好' && repeatRow.display?.nick === '观众甲' && repeatRow.kind === undefined, repeatRow);
    check('matrix.bad_envelopes_no_rows', rowsOf(vB).every(row => !['坏类型', '坏版本', '未知类型', '坏版本'].includes(row.nick)) && !rowsOf(vB).some(row => row.display && ['未知类型', '坏版本'].includes(row.display.body)), {rows: rowsOf(vB).map(row => row.state)});
    check('matrix.second_chat_queued', stateOf(vB, row => row.content === '画面很清楚') === 'pending', stateOf(vB, row => row.content === '画面很清楚'));
    const pendingAfterMatrix = rowsOf(vB).filter(row => row.state === 'pending').length + rowsOf(vB).filter(row => row.state === 'received' && row.kind).length;
    check('matrix.pending_count', pendingAfterMatrix === 6, {pending: pendingAfterMatrix});

    // Bridge log carries the subscription start/connect lines.
    await sleep(150);
    const logText1 = fs.existsSync(bridgeLogPath) ? fs.readFileSync(bridgeLogPath, 'utf8') : '';
    check('bridge.log_start', logText1.includes('start: base_port=8796 port_file='), {lines: logText1.split('\n').length});
    check('bridge.log_connected', logText1.includes(`connected port ${port1}`), {tail: logText1.split('\n').slice(-3)});

    // ---------------------------------------------------------------- phase C
    // Queue cap: 16 pending rows, the 17th chat is dropped as chat_full.
    const fillers = [];
    for (let i = 1; i <= 10; i++) {
      fillers.push(env('Chat', `f-${i}`, {actor: actor(`填充观众${i}`, `u-f${i}`), data: {content: `填充消息${i}`}}));
    }
    s1.write(fillers);
    const filled = await waitInbox('fillers queued', 'v => (v.comments || []).filter(c => c.state === "pending").length >= 12', {timeout: 6000, interval: 100});
    must(filled.matched, 'fillers not queued');
    const vC1 = filled.view;
    const fullBase = statsDelta(base, vC1.stream_stats);
    // 2 chats + 10 fillers pending; 4 social rows received.
    const openNow = rowsOf(vC1).filter(row => row.state === 'pending').length + rowsOf(vC1).filter(row => row.state === 'received' && row.kind).length;
    check('queue.filled_to_16', openNow === 16, {open: openNow, pending: rowsOf(vC1).filter(row => row.state === 'pending').length});
    const overflow = env('Chat', 'f-11', {actor: actor('溢出观众', 'u-f11'), data: {content: '溢出消息'}});
    s1.write([overflow]);
    const overflowed = await waitInbox('overflow chat_full', 'v => (v.comments || []).some(c => c.state === "chat_full")', {timeout: 6000, interval: 100});
    must(overflowed.matched, 'overflow row not observed');
    const vC2 = overflowed.view;
    snap('queue_full', vC2);
    checkStats('queue', base, vC2.stream_stats, {dropped: 1, dropped_chat: 1, grouped_chat: 0, displaced_chat: 0});
    const fullRow = rowByDisplay(vC2, '溢出消息', '溢出观众');
    check('queue.overflow_row', !!fullRow && fullRow.state === 'chat_full', fullRow);
    const overflowDelta = statsDelta(fullBase, vC2.stream_stats);
    check('queue.overflow_delta', overflowDelta.dropped_chat === 1 && overflowDelta.dropped === 1, overflowDelta);

    // ---------------------------------------------------------------- phase D
    // Disconnect/reconnect: counters, reconnect flag, pending/seen reset.
    const beforeDrop = vC2;
    const connectsBefore = beforeDrop.stream_stats.connects;
    s1.drop();
    const dropped = await waitInbox('reconnecting observed', 'v => v.stream_connected === false', {timeout: 3000, interval: 50, sample: SAMPLE_CONN});
    check('reconnect.disconnect_observed', dropped.matched === true, {matched: dropped.matched});
    check('reconnect.reconnecting_flag', dropped.samples.some(sample => sample.s.reconnecting === true), dropped.samples.map(sample => sample.s));
    const reconnected = await waitInbox('reconnected', `v => v.stream_connected === true && v.stream_stats && v.stream_stats.connects >= ${connectsBefore + 1} && v.stream_port === ${port1}`, {timeout: 9000, interval: 100, sample: SAMPLE_CONN});
    must(reconnected.matched, 'bridge did not reconnect: ' + JSON.stringify(reconnected.view?.stream_stats));
    const vD = reconnected.view;
    snap('reconnected', vD);
    check('reconnect.connected', vD.stream_connected === true && vD.stream_reconnecting === false && vD.stream_port === port1, {connected: vD.stream_connected, port: vD.stream_port});
    check('reconnect.connects_incremented', vD.stream_stats.connects === connectsBefore + 1 && s1.connections === 2, {connects: vD.stream_stats.connects, server: s1.connections});
    const reconnectDelta = statsDelta(beforeDrop.stream_stats, vD.stream_stats);
    check('reconnect.greeting_counted', reconnectDelta.lines === 1 && reconnectDelta.parsed === 1 && reconnectDelta.live_updates === 1, reconnectDelta);
    const oldChatRow = rowByContent(vD, '主播晚上好');
    const filler1Row = rowByContent(vD, '填充消息1');
    const oldGiftRow = rowByNickKind(vD, '观众丙', 'gift');
    check('reconnect.pending_rows_reverted', oldChatRow?.state === 'received' && filler1Row?.state === 'received' && oldGiftRow?.state === 'received', {oldChat: oldChatRow?.state, filler1: filler1Row?.state, gift: oldGiftRow?.state});
    const fullStill = rowByDisplay(vD, '溢出消息', '溢出观众');
    check('reconnect.overflow_row_kept', fullStill?.state === 'chat_full', fullStill?.state);
    s1.write([env('Chat', 'r-chat-1', {actor: actor('观众甲', 'u-101'), data: {content: '主播晚上好'}})]);
    const afterReset = await waitInbox('seen cleared on reconnect', 'v => (v.comments || []).filter(c => c.content === "主播晚上好").some(c => c.state === "pending")', {timeout: 6000, interval: 100});
    must(afterReset.matched, 'chat with cleared seen did not queue');
    const vD2 = afterReset.view;
    check('reconnect.seen_cleared', vD2.stream_stats.repeated_chat === vD.stream_stats.repeated_chat && vD2.stream_stats.repeated_chat === 1, {before: vD.stream_stats.repeated_chat, after: vD2.stream_stats.repeated_chat});
    check('reconnect.rows_states', same(rowsByContent(vD2, '主播晚上好').map(row => row.state), ['received', 'pending']), {states: rowsByContent(vD2, '主播晚上好').map(row => row.state)});

    // ---------------------------------------------------------------- phase E
    // Manual social preview/confirm through the single director gate.
    s1.write([env('EnterRoom', 'm-enter-man', {actor: actor('手动观众', 'u-201')})]);
    const joinReady = await waitInbox('manual join row', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "手动观众")', {timeout: 5000, interval: 80});
    must(joinReady.matched, 'manual join row missing');
    const joinMan = rowByNickKind(joinReady.view, '手动观众', 'join');
    const welcomePreview = await inboxRaw('preview_welcome', {id: joinMan.id});
    must(welcomePreview.ok, 'preview_welcome: ' + welcomePreview.error);
    const pw = welcomePreview.value;
    snap('preview_welcome', pw);
    check('manual.preview_welcome', pw.review?.welcome === true && pw.review?.gift === false && pw.review?.follow === false && pw.review?.like === false && pw.review?.comment_id === joinMan.id && pw.review?.answer === '欢迎手动观众进入直播间！', pw.review);
    check('manual.preview_welcome_row_state', stateOf(pw, row => row.id === joinMan.id) === 'candidate', stateOf(pw, row => row.id === joinMan.id));
    const secondPreview = await inboxRaw('preview_welcome', {id: joinMan.id});
    check('manual.preview_second_busy', secondPreview.ok === false && secondPreview.error === 'BUSY', secondPreview);
    const welcomeConfirm = await inboxRaw('confirm', {id: pw.review.id});
    must(welcomeConfirm.ok, 'confirm welcome: ' + welcomeConfirm.error);
    const cw = welcomeConfirm.value;
    check('manual.welcome_confirm_busy', cw.voice?.busy === true, cw.voice);
    check('manual.welcome_speaking_row', stateOf(cw, row => row.id === joinMan.id) === 'speaking', stateOf(cw, row => row.id === joinMan.id));
    const welcomeDone = await waitInbox('welcome completed', `v => { const row = (v.comments || []).find(c => c.id === ${joinMan.id}); return !!row && row.state === "welcomed" && v.voice && v.voice.busy === false; }`, {timeout: 45000, interval: 150});
    must(welcomeDone.matched, 'manual welcome did not complete');
    const vE1 = welcomeDone.view;
    snap('manual_welcome_done', vE1);
    check('manual.welcome_state', stateOf(vE1, row => row.id === joinMan.id) === 'welcomed', stateOf(vE1, row => row.id === joinMan.id));
    check('manual.welcome_voice_completed', vE1.voice?.completed === true && vE1.voice?.code === 'COMPLETED', vE1.voice);
    check('manual.welcome_no_timing', vE1.last_timing === null, {last_timing: vE1.last_timing});

    s1.write([env('Gift', 'm-gift-man', {actor: actor('送礼观众', 'u-202'), data: {item: '星光棒', count: 1, value: 20}, settled: true})]);
    const giftReady = await waitInbox('manual gift row', 'v => (v.comments || []).some(c => c.kind === "gift" && c.nick === "送礼观众")', {timeout: 5000, interval: 80});
    must(giftReady.matched, 'manual gift row missing');
    const giftMan = rowByNickKind(giftReady.view, '送礼观众', 'gift');
    const giftPreview = await inboxRaw('preview_gift', {id: giftMan.id});
    must(giftPreview.ok, 'preview_gift: ' + giftPreview.error);
    const pg = giftPreview.value;
    snap('preview_gift', pg);
    check('manual.preview_gift', pg.review?.gift === true && pg.review?.comment_id === giftMan.id && pg.review?.answer === '谢谢送礼观众送来的星光棒！', pg.review);
    const giftConfirm = await inboxRaw('confirm', {id: pg.review.id});
    must(giftConfirm.ok, 'confirm gift: ' + giftConfirm.error);
    const cg = giftConfirm.value;
    check('manual.gift_confirm_busy', cg.voice?.busy === true && stateOf(cg, row => row.id === giftMan.id) === 'speaking', {voice: cg.voice, state: stateOf(cg, row => row.id === giftMan.id)});
    const giftDone = await waitInbox('gift thanked', `v => { const row = (v.comments || []).find(c => c.id === ${giftMan.id}); return !!row && row.state === "thanked" && v.voice && v.voice.busy === false; }`, {timeout: 45000, interval: 150});
    must(giftDone.matched, 'manual gift did not complete');
    const vE2 = giftDone.view;
    snap('manual_gift_done', vE2);
    check('manual.gift_state', stateOf(vE2, row => row.id === giftMan.id) === 'thanked', stateOf(vE2, row => row.id === giftMan.id));
    check('manual.gift_voice_completed', vE2.voice?.completed === true && vE2.voice?.code === 'COMPLETED', vE2.voice);

    // ---------------------------------------------------------------- phase F
    // Policy revisions: required / stale / invalid / applied.
    const vF = await status();
    const policy0 = vF.gift_policy;
    const prefs0 = vF.conversation_preferences;
    check('policy.revisions_start', vF.gift_revision === 0 && vF.conversation_revision === 0, {gift: vF.gift_revision, conversation: vF.conversation_revision});
    const missingGiftRev = await inboxRaw('configure_gifts', {giftPolicy: FILLER_POLICY});
    check('policy.gift_requires_revision', missingGiftRev.ok === false && missingGiftRev.error === 'POLICY_REVISION_REQUIRED', missingGiftRev);
    const staleGiftRev = await inboxRaw('configure_gifts', {giftPolicy: FILLER_POLICY, expectedRevision: 1});
    check('policy.gift_stale_revision', staleGiftRev.ok === false && staleGiftRev.error === 'POLICY_REVISION_STALE', staleGiftRev);
    const badPolicy = await inboxRaw('configure_gifts', {giftPolicy: {...FILLER_POLICY, ordinary: '谢谢光临'}, expectedRevision: 0});
    check('policy.gift_invalid_template', badPolicy.ok === false && badPolicy.error === 'GIFT_POLICY_INVALID', badPolicy);
    const giftSaved = await inboxRaw('configure_gifts', {giftPolicy: FILLER_POLICY, expectedRevision: 0});
    must(giftSaved.ok, 'configure_gifts: ' + giftSaved.error);
    const gs = giftSaved.value;
    snap('gift_policy_saved', gs);
    check('policy.gift_saved', gs.gift_revision === 1 && same(gs.gift_policy, FILLER_POLICY), {revision: gs.gift_revision, policy: gs.gift_policy});
    const replayGift = await inboxRaw('configure_gifts', {giftPolicy: FILLER_POLICY, expectedRevision: 0});
    check('policy.gift_replay_stale', replayGift.ok === false && replayGift.error === 'POLICY_REVISION_STALE', replayGift);

    const missingConvRev = await inboxRaw('configure_conversation', {conversationPreferences: prefs0});
    check('policy.conversation_requires_revision', missingConvRev.ok === false && missingConvRev.error === 'POLICY_REVISION_REQUIRED', missingConvRev);
    const staleConvRev = await inboxRaw('configure_conversation', {conversationPreferences: {...prefs0, blocked_words: ['广告']}, expectedRevision: 9});
    check('policy.conversation_stale_revision', staleConvRev.ok === false && staleConvRev.error === 'POLICY_REVISION_STALE', staleConvRev);
    const badConv = await inboxRaw('configure_conversation', {conversationPreferences: {...prefs0, max_reply_chars: 10}, expectedRevision: 0});
    check('policy.conversation_invalid_limit', badConv.ok === false && badConv.error === 'CONVERSATION_PREFS_INVALID', badConv);
    const convSaved = await inboxRaw('configure_conversation', {conversationPreferences: {...prefs0, blocked_words: ['广告']}, expectedRevision: 0});
    must(convSaved.ok, 'configure_conversation: ' + convSaved.error);
    const cs = convSaved.value;
    snap('conversation_saved', cs);
    check('policy.conversation_saved', cs.conversation_revision === 1 && same(cs.conversation_preferences.blocked_words, ['广告']) && cs.conversation_preferences.speak_refusal === true, {revision: cs.conversation_revision, prefs: cs.conversation_preferences});

    // ---------------------------------------------------------------- phase G
    // Auto social through the clock: merge windows and director permits.
    const enabledGifts = await inboxOk('enable_auto_gifts');
    const enabledWelcome = await inboxOk('enable_auto_welcome');
    const enabledFollow = await inboxOk('enable_auto_follow');
    const enabledLikes = await inboxOk('enable_auto_likes');
    check('auto.flags_enabled', enabledGifts.auto_gifts === true && enabledWelcome.auto_welcome === true && enabledFollow.auto_follow === true && enabledLikes.auto_like === true, {gifts: enabledLikes.auto_gifts, welcome: enabledLikes.auto_welcome, follow: enabledLikes.auto_follow, like: enabledLikes.auto_like});

    // auto welcome (welcome_secs = 1)
    s1.write([env('EnterRoom', 'a-enter-1', {actor: actor('自动观众', 'u-301')})]);
    const autoJoinReady = await waitInbox('auto join row', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "自动观众")', {timeout: 5000, interval: 80});
    must(autoJoinReady.matched, 'auto join row missing');
    await sleep(350);
    const windowView = await status();
    const autoJoinRow = rowByNickKind(windowView, '自动观众', 'join');
    check('auto.welcome_window_holds', autoJoinRow?.state === 'received' && autoJoinRow?.id === rowByNickKind(autoJoinReady.view, '自动观众', 'join')?.id && !(windowView.voice?.busy === true), {state: autoJoinRow?.state, voice: windowView.voice});
    const autoWelcomeDone = await waitInbox('auto welcome done', 'v => { const row = (v.comments || []).find(c => c.kind === "join" && c.nick === "自动观众"); return !!row && row.state === "welcomed"; }', {timeout: 50000, interval: 150});
    must(autoWelcomeDone.matched, 'auto welcome did not complete: ' + JSON.stringify(autoWelcomeDone.view?.comments?.filter(row => row.kind === 'join').map(row => ({nick: row.nick, state: row.state}))));
    const vG1 = autoWelcomeDone.view;
    snap('auto_welcome_done', vG1);
    check('auto.welcome_state', stateOf(vG1, row => row.kind === 'join' && row.nick === '自动观众') === 'welcomed', stateOf(vG1, row => row.kind === 'join' && row.nick === '自动观众'));
    await sleep(200);
    const vG1s = await status();
    check('auto.welcome_voice_completed', vG1s.voice?.completed === true && vG1s.voice?.busy === false, vG1s.voice);

    // auto follow (follow_secs = 1)
    s1.write([env('Follow', 'a-follow-1', {actor: actor('关注观众', 'u-302')})]);
    const autoFollowDone = await waitInbox('auto follow done', 'v => { const row = (v.comments || []).find(c => c.kind === "follow" && c.nick === "关注观众"); return !!row && row.state === "thanked"; }', {timeout: 50000, interval: 150});
    must(autoFollowDone.matched, 'auto follow did not complete');
    const vG2 = autoFollowDone.view;
    snap('auto_follow_done', vG2);
    check('auto.follow_state', stateOf(vG2, row => row.kind === 'follow' && row.nick === '关注观众') === 'thanked', stateOf(vG2, row => row.kind === 'follow' && row.nick === '关注观众'));
    await sleep(200);
    const vG2s = await status();
    check('auto.follow_voice_completed', vG2s.voice?.completed === true && vG2s.voice?.busy === false, vG2s.voice);

    // auto gifts merged (merge_secs = 1, two gifts same item)
    const settledBase = vG2s.stream_stats.settled_gifts;
    s1.write([
      env('Gift', 'a-gift-1', {actor: actor('送礼甲', 'u-303'), data: {item: '小心心', count: 2, value: 6}, settled: true}),
      env('Gift', 'a-gift-2', {actor: actor('送礼乙', 'u-304'), data: {item: '小心心', count: 1, value: 3}, settled: true}),
    ]);
    const giftPairReady = await waitInbox('auto gift rows', 'v => (v.comments || []).filter(c => c.kind === "gift" && ["送礼甲","送礼乙"].includes(c.nick)).length === 2', {timeout: 5000, interval: 80});
    must(giftPairReady.matched, 'auto gift rows missing');
    await sleep(350);
    const giftWindowView = await status();
    const pairBefore = rowsOf(giftWindowView).filter(row => row.kind === 'gift' && ['送礼甲', '送礼乙'].includes(row.nick));
    check('auto.gift_window_holds', pairBefore.length === 2 && pairBefore.every(row => row.state === 'received') && !(giftWindowView.voice?.busy === true), {states: pairBefore.map(row => row.state), voice: giftWindowView.voice});
    const giftMerged = await waitInbox('auto gift merged', 'v => { const rows = (v.comments || []).filter(c => c.kind === "gift" && ["送礼甲","送礼乙"].includes(c.nick)); return rows.length === 2 && rows.every(r => r.state === "thanked"); }', {timeout: 60000, interval: 150});
    must(giftMerged.matched, 'auto gifts did not merge: ' + JSON.stringify(giftMerged.view?.comments?.filter(row => row.kind === 'gift').map(row => ({nick: row.nick, state: row.state}))));
    const vG3 = giftMerged.view;
    snap('auto_gift_merged', vG3);
    check('auto.gift_merged_both_thanked', rowsOf(vG3).filter(row => row.kind === 'gift' && ['送礼甲', '送礼乙'].includes(row.nick)).map(row => row.state).join(',') === 'thanked,thanked', rowsOf(vG3).filter(row => row.kind === 'gift').map(row => [row.nick, row.state]));
    check('auto.gift_settled_counter', vG3.stream_stats.settled_gifts - settledBase === 2, {delta: vG3.stream_stats.settled_gifts - settledBase});
    await sleep(200);
    const vG3s = await status();
    check('auto.gift_voice_completed', vG3s.voice?.completed === true && vG3s.voice?.busy === false, vG3s.voice);

    // auto likes (like_min = 2, like_secs = 2, two likes merge to total 2)
    s1.write([
      env('Like', 'a-like-1', {actor: actor('点赞甲', 'u-305'), data: {count: 1}}),
      env('Like', 'a-like-2', {actor: actor('点赞乙', 'u-306'), data: {count: 1}}),
    ]);
    const likeDone = await waitInbox('auto like thanked', 'v => { const row = (v.comments || []).find(c => c.kind === "like" && c.nick === "点赞甲"); return !!row && row.state === "thanked"; }', {timeout: 60000, interval: 150});
    must(likeDone.matched, 'auto like did not complete');
    const vG4 = likeDone.view;
    snap('auto_like_done', vG4);
    check('auto.like_state', stateOf(vG4, row => row.kind === 'like' && row.nick === '点赞甲') === 'thanked', stateOf(vG4, row => row.kind === 'like' && row.nick === '点赞甲'));
    await sleep(200);
    const vG4s = await status();
    check('auto.like_voice_completed', vG4s.voice?.completed === true && vG4s.voice?.busy === false, vG4s.voice);

    for (const [action, flag] of [['disable_auto_gifts', 'auto_gifts'], ['disable_auto_welcome', 'auto_welcome'], ['disable_auto_follow', 'auto_follow'], ['disable_auto_likes', 'auto_like']]) {
      const res = await inboxOk(action);
      must(res[flag] === false, action + ' did not clear ' + flag);
    }
    const autoOff = await status();
    check('auto.flags_disabled', autoOff.auto_gifts === false && autoOff.auto_welcome === false && autoOff.auto_follow === false && autoOff.auto_like === false, {gifts: autoOff.auto_gifts, welcome: autoOff.auto_welcome, follow: autoOff.auto_follow, like: autoOff.auto_like});

    // remember_gifters covers the subscription bridge as well: a settled gift
    // from the direct stream persists under its hashed viewer key (auto gifts
    // are off here so the row stays received and cannot race the next phase).
    const rememberOn = await inboxRaw('configure_conversation', {conversationPreferences: {...autoOff.conversation_preferences, remember_gifters: true}, expectedRevision: 1});
    must(rememberOn.ok, 'configure_conversation remember_gifters: ' + rememberOn.error);
    check('remember.preference_saved', rememberOn.value.conversation_revision === 2 && rememberOn.value.conversation_preferences.remember_gifters === true, {revision: rememberOn.value.conversation_revision, remember: rememberOn.value.conversation_preferences.remember_gifters});
    const subscribeGiftAt = now();
    s1.write([env('Gift', 'sub-gift-remember', {actor: actor('记礼常客', 'u-remember-sub'), data: {item: '小心心', count: 1, value: 5}, settled: true})]);
    const subGiftSeen = await waitInbox('subscription settled gift row', 'v => (v.comments || []).some(c => c.kind === "gift" && c.nick === "记礼常客")', {timeout: 5000, interval: 80});
    must(subGiftSeen.matched, 'subscription settled gift row missing');
    const subKey = viewerKey('roomA', 'u-remember-sub');
    const subMemory = await waitSetting(MEMORY_KEY, value => !!value && Object.prototype.hasOwnProperty.call(value.parsed, subKey), 8000);
    must(subMemory.matched, 'subscription remember_gifters memory was not persisted: ' + JSON.stringify(subMemory).slice(0, 400));
    const subStored = subMemory.value;
    family.subscriptionMemory = {key: subKey, storedAt: subStored.parsed[subKey], observedAt: subscribeGiftAt, updated_at: subStored.updated_at};
    check('remember.setting_persisted', Math.abs(subStored.parsed[subKey] - subscribeGiftAt) < 20000, {stored: subStored.parsed[subKey], observed: subscribeGiftAt});
    check('remember.raw_is_hashed_only', !subStored.raw.includes('u-remember-sub') && !subStored.raw.includes('roomA') && !subStored.raw.includes('记礼常客'), {raw: subStored.raw.slice(0, 160)});

    // ---------------------------------------------------------------- phase H
    // Room generation switch: adopt generation 2, revoke old social rows,
    // drop stale generation events, keep routing current generation.
    const vH0 = await status();
    const hBase = vH0.stream_stats;
    s1.write([env('EnterRoom', 'g-enter-1', {actor: actor('跨代观众', 'u-401'), generation: 1})]);
    const genJoin = await waitInbox('gen1 join row', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "跨代观众")', {timeout: 5000, interval: 80});
    must(genJoin.matched, 'gen1 join row missing');
    check('generation.join_pending_social', stateOf(genJoin.view, row => row.kind === 'join' && row.nick === '跨代观众') === 'received', stateOf(genJoin.view, row => row.kind === 'join' && row.nick === '跨代观众'));
    s1.write([env('LiveStatus', 'g-ls-gen2', {generation: 2, data: {live: true, name: '第二代直播间'}})]);
    const genSwitched = await waitInbox('gen2 adopted', 'v => { const row = (v.comments || []).find(c => c.kind === "join" && c.nick === "跨代观众"); return !!row && row.state === "expired" && v.room_name === "第二代直播间"; }', {timeout: 6000, interval: 100});
    must(genSwitched.matched, 'generation switch not observed');
    const vH1 = genSwitched.view;
    snap('generation_switch', vH1);
    check('generation.old_social_revoked', stateOf(vH1, row => row.kind === 'join' && row.nick === '跨代观众') === 'expired', stateOf(vH1, row => row.kind === 'join' && row.nick === '跨代观众'));
    check('generation.room_updated', vH1.room_name === '第二代直播间' && vH1.room_live === true && vH1.stream_stats.live_updates - hBase.live_updates === 1, {name: vH1.room_name, live_updates: vH1.stream_stats.live_updates - hBase.live_updates});
    s1.write([env('Chat', 'g-stale-1', {actor: actor('旧代观众', 'u-402'), generation: 1, data: {content: '旧代消息'}})]);
    const staleSeen = await waitInbox('stale generation counted', 'v => (v.stream_stats || {}).stale_generation >= 1', {timeout: 5000, interval: 80});
    must(staleSeen.matched, 'stale generation not counted');
    const vH2 = staleSeen.view;
    check('generation.stale_dropped', !rowsOf(vH2).some(row => row.content === '旧代消息' || (row.display && row.display.body === '旧代消息')), {rows: rowsOf(vH2).length});
    s1.write([env('Chat', 'g-chat-2', {actor: actor('新代观众', 'u-403'), generation: 2, data: {content: '新房代消息'}})]);
    const genChat = await waitInbox('gen2 chat queued', 'v => { const row = (v.comments || []).find(c => c.content === "新房代消息"); return !!row && row.state === "pending"; }', {timeout: 5000, interval: 80});
    must(genChat.matched, 'gen2 chat not queued');
    check('generation.new_chat_queued', stateOf(genChat.view, row => row.content === '新房代消息') === 'pending', stateOf(genChat.view, row => row.content === '新房代消息'));

    // Same-UID 10-minute greeting cooldown (subscription path): the generation
    // switch cleared viewer dedup, so u-301 can join again; auto welcome must
    // skip the already-greeted UID while greeting a fresh viewer.
    const coolWelcomeOn = await inboxOk('enable_auto_welcome');
    check('cooldown.auto_welcome_on', coolWelcomeOn.auto_welcome === true && coolWelcomeOn.voice_mode === true, {welcome: coolWelcomeOn.auto_welcome, voice_mode: coolWelcomeOn.voice_mode});
    s1.write([
      env('EnterRoom', 'g-cool-repeat', {actor: actor('自动观众', 'u-301'), generation: 2}),
      env('EnterRoom', 'g-cool-fresh', {actor: actor('冷却新观众', 'u-408'), generation: 2}),
    ]);
    const coolRows = await waitInbox('cooldown pair rows', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "冷却新观众") && (v.comments || []).filter(c => c.kind === "join" && c.nick === "自动观众").length >= 2', {timeout: 6000, interval: 100});
    must(coolRows.matched, 'cooldown pair rows missing');
    const coolRepeatRow = rowsOf(coolRows.view).find(row => row.kind === 'join' && row.nick === '自动观众' && row.id !== autoJoinRow.id);
    const coolFreshRow = rowByNickKind(coolRows.view, '冷却新观众', 'join');
    const coolFreshDone = await waitInbox('cooldown fresh welcomed', `v => { const row = (v.comments || []).find(c => c.id === ${coolFreshRow.id}); return !!row && row.state === "welcomed"; }`, {timeout: 50000, interval: 150});
    must(coolFreshDone.matched, 'fresh viewer was not greeted: ' + stateOf(coolFreshDone.view, row => row.id === coolFreshRow.id));
    await sleep(300);
    const coolDoneView = await status();
    snap('subscription_cooldown', coolDoneView);
    check('cooldown.repeat_uid_skipped', stateOf(coolDoneView, row => row.id === coolRepeatRow.id) === 'received', stateOf(coolDoneView, row => row.id === coolRepeatRow.id));
    check('cooldown.fresh_uid_welcomed', stateOf(coolDoneView, row => row.id === coolFreshRow.id) === 'welcomed' && coolDoneView.voice?.completed === true && coolDoneView.voice?.busy === false, {fresh: stateOf(coolDoneView, row => row.id === coolFreshRow.id), voice: coolDoneView.voice});
    family.subscriptionCooldown = {repeatEvent: 'g-cool-repeat', uid: 'u-301', repeatRowId: coolRepeatRow.id, freshRowId: coolFreshRow.id, freshEvent: 'g-cool-fresh'};
    const coolOff = await inboxOk('disable_auto_welcome');
    check('cooldown.auto_welcome_off', coolOff.auto_welcome === false, coolOff.auto_welcome);

    // ---------------------------------------------------------------- phase I
    // Port shift: rewrite the port file to a second loopback source and drop
    // the active connection; the bridge must re-read the file and adopt it.
    const s2 = new EventServer('s2');
    s2.greeting = {room: {id: 'roomA', generation: 2}, live: true, name: '夜航测试间'};
    const port2 = await s2.start(await pickEventPort([port1]));
    family.eventPort2 = port2;
    fs.writeFileSync(portFile, String(port2) + '\n', 'utf8');
    const beforeShift = await status();
    const connectsBeforeShift = beforeShift.stream_stats.connects;
    s1.drop();
    const shiftDrop = await waitInbox('port shift drop observed', 'v => v.stream_connected === false', {timeout: 3000, interval: 50, sample: SAMPLE_CONN});
    check('portshift.disconnect_observed', shiftDrop.matched === true && shiftDrop.samples.some(sample => sample.s.reconnecting === true), shiftDrop.samples.map(sample => sample.s));
    const shifted = await waitInbox('port switched', `v => v.stream_connected === true && v.stream_port === ${port2} && v.stream_stats && v.stream_stats.connects >= ${connectsBeforeShift + 1}`, {timeout: 10000, interval: 100, sample: SAMPLE_CONN});
    must(shifted.matched, 'bridge did not adopt shifted port ' + port2 + ': ' + JSON.stringify(shifted.view?.stream_stats));
    const vI = shifted.view;
    snap('port_shifted', vI);
    check('portshift.port_adopted', vI.stream_port === port2 && s2.connections === 1, {port: vI.stream_port, s2: s2.connections});
    check('portshift.connects_incremented', vI.stream_stats.connects === connectsBeforeShift + 1, {connects: vI.stream_stats.connects});
    const shiftDelta = statsDelta(beforeShift.stream_stats, vI.stream_stats);
    check('portshift.greeting_counted', shiftDelta.lines === 1 && shiftDelta.parsed === 1, shiftDelta);
    check('portshift.pending_reset', stateOf(vI, row => row.content === '新房代消息') === 'received', stateOf(vI, row => row.content === '新房代消息'));
    await sleep(150);
    const logText2 = fs.readFileSync(bridgeLogPath, 'utf8');
    check('portshift.log_connected', logText2.includes(`connected port ${port2}`), {tail: logText2.split('\n').slice(-4)});
    s2.write([env('Chat', 'p-chat-1', {actor: actor('换端口观众', 'u-404'), generation: 2, data: {content: '换端口成功'}})]);
    const shiftChat = await waitInbox('portshift chat queued', 'v => { const row = (v.comments || []).find(c => c.content === "换端口成功"); return !!row && row.state === "pending"; }', {timeout: 5000, interval: 80});
    must(shiftChat.matched, 'chat over shifted port not queued');

    // ---------------------------------------------------------------- phase I2
    // Safety mute: stops an in-flight voice, marks playback_stopped and blocks
    // every new permit until the operator clears the safety flag.
    s2.write([env('EnterRoom', 'm-enter-mute', {actor: actor('静音测试', 'u-405'), generation: 2})]);
    const muteJoin = await waitInbox('mute join row', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "静音测试")', {timeout: 5000, interval: 80});
    must(muteJoin.matched, 'mute join row missing');
    const muteRow = rowByNickKind(muteJoin.view, '静音测试', 'join');
    const mutePreview = await inboxRaw('preview_welcome', {id: muteRow.id});
    must(mutePreview.ok, 'preview_welcome (mute): ' + mutePreview.error);
    check('mute.preview', mutePreview.value.review?.welcome === true && mutePreview.value.review?.answer === '欢迎静音测试进入直播间！', mutePreview.value.review);
    const muteConfirm = await inboxRaw('confirm', {id: mutePreview.value.review.id});
    must(muteConfirm.ok, 'confirm (mute): ' + muteConfirm.error);
    check('mute.confirm_busy', muteConfirm.value.voice?.busy === true, muteConfirm.value.voice);
    const muteReceipt = await call('live_safety', {action: 'mute'});
    must(muteReceipt.ok, 'safety mute: ' + muteReceipt.error);
    snap('mute_receipt', muteReceipt.value);
    check('mute.receipt', muteReceipt.value.muted === true && muteReceipt.value.takeover === false, muteReceipt.value);
    const muteDone = await waitInbox('mute stopped voice', `v => { const row = (v.comments || []).find(c => c.id === ${muteRow.id}); return !!row && row.state === "playback_stopped" && v.voice && v.voice.busy === false; }`, {timeout: 15000, interval: 120});
    must(muteDone.matched, 'mute did not stop in-flight voice: row=' + stateOf(muteDone.view, row => row.id === muteRow.id));
    const vI2 = muteDone.view;
    snap('mute_stopped', vI2);
    check('mute.playback_stopped', stateOf(vI2, row => row.id === muteRow.id) === 'playback_stopped' && vI2.voice?.completed === false, {state: stateOf(vI2, row => row.id === muteRow.id), voice: vI2.voice});
    check('mute.voice_code', ['SOFTWARE_STOPPED', 'CANCELLED'].includes(vI2.voice?.code), vI2.voice);
    check('mute.flags', vI2.muted === true && vI2.takeover === false, {muted: vI2.muted, takeover: vI2.takeover});

    s2.write([env('EnterRoom', 'm-enter-block', {actor: actor('静音拦截', 'u-406'), generation: 2})]);
    const blockJoin = await waitInbox('mute block join', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "静音拦截")', {timeout: 5000, interval: 80});
    must(blockJoin.matched, 'mute block join row missing');
    const blockRow = rowByNickKind(blockJoin.view, '静音拦截', 'join');
    const blockPreview = await inboxRaw('preview_welcome', {id: blockRow.id});
    must(blockPreview.ok, 'preview_welcome (blocked): ' + blockPreview.error);
    const blockConfirm = await inboxRaw('confirm', {id: blockPreview.value.review.id});
    check('mute.confirm_blocked', blockConfirm.ok === false && blockConfirm.error === 'BUSY', blockConfirm);
    const afterBlock = await status();
    check('mute.blocked_row_candidate', stateOf(afterBlock, row => row.id === blockRow.id) === 'candidate', stateOf(afterBlock, row => row.id === blockRow.id));
    const clearedReview = await inboxRaw('configure_gifts', {giftPolicy: FILLER_POLICY, expectedRevision: 1});
    must(clearedReview.ok, 'configure_gifts (cleanup): ' + clearedReview.error);
    check('policy.unchanged_revision', clearedReview.value.gift_revision === 1 && clearedReview.value.review === null, {revision: clearedReview.value.gift_revision, review: clearedReview.value.review});
    check('mute.review_cleanup_state', stateOf(clearedReview.value, row => row.id === blockRow.id) === 'received', stateOf(clearedReview.value, row => row.id === blockRow.id));

    // ---------------------------------------------------------------- phase J
    // Switch the live mode to mixed: the bridge stays up, pending rows expire
    // and the safety flag persists until the operator re-enables automation.
    const mixedStart = await inboxOk('start_mixed');
    snap('mixed_start', mixedStart);
    check('mixed.mode_flags', mixedStart.voice_mode === true && mixedStart.conversation === true && mixedStart.mixed === true && mixedStart.listening === true, {voice_mode: mixedStart.voice_mode, conversation: mixedStart.conversation, mixed: mixedStart.mixed, listening: mixedStart.listening});
    check('mixed.bridge_kept', mixedStart.stream_connected === true && mixedStart.stream_port === port2 && mixedStart.stream_stats.connects === connectsBeforeShift + 1, {port: mixedStart.stream_port, connects: mixedStart.stream_stats.connects});
    check('mixed.rows_expired', mixedStart.comments.length > 0 && mixedStart.comments.every(row => !['pending', 'candidate', 'queued_review', 'received'].includes(row.state) || row.kind === undefined || row.state !== 'pending'), {states: [...new Set(mixedStart.comments.map(row => row.state))]});
    check('mixed.pending_row_expired', stateOf(mixedStart, row => row.content === '换端口成功') === 'expired', stateOf(mixedStart, row => row.content === '换端口成功'));
    check('mixed.safety_persisted', mixedStart.muted === true && mixedStart.takeover === false, {muted: mixedStart.muted, takeover: mixedStart.takeover});

    // ---------------------------------------------------------------- phase L
    // Smart review loop: enable clears the safety flags, auto speak arms the
    // dispatch, then FAQ/fallback/blocked words are driven by real stream input.
    const smartOn = await inboxOk('enable_smart');
    snap('smart_on', smartOn);
    check('smart.enabled', smartOn.smart_review === true && smartOn.auto_speak === false, {smart: smartOn.smart_review, auto_speak: smartOn.auto_speak});
    check('smart.clears_safety', smartOn.muted === false && smartOn.takeover === false, {muted: smartOn.muted, takeover: smartOn.takeover});
    const speakOn = await inboxOk('enable_auto_speak');
    check('smart.auto_speak_on', speakOn.auto_speak === true && speakOn.smart_review === true, {auto_speak: speakOn.auto_speak});

    // Grouping: two identical questions in one window -> second is chat_grouped.
    s2.write([
      env('Chat', 's-q1', {actor: actor('提问甲', 'u-501'), generation: 2, data: {content: '有什么节目？'}}),
      env('Chat', 's-q2', {actor: actor('提问乙', 'u-502'), generation: 2, data: {content: '有什么节目？'}}),
    ]);
    const grouped = await waitInbox('question grouped', 'v => (v.comments || []).some(c => c.state === "chat_grouped")', {timeout: 8000, interval: 80});
    must(grouped.matched, 'grouped chat row not observed');
    const vN0 = grouped.view;
    const groupedRow = rowByDisplay(vN0, '有什么节目？', '提问乙');
    const questionRow = rowByContent(vN0, '有什么节目？');
    check('smart.grouped_row', !!groupedRow && groupedRow.state === 'chat_grouped' && groupedRow.kind === undefined, groupedRow);
    check('smart.grouped_counter', vN0.stream_stats.grouped_chat >= 1, {grouped_chat: vN0.stream_stats.grouped_chat});
    must(!!questionRow, 'first question row missing');
    const firstQId = questionRow.id;

    const answered = await waitInbox('faq answered', `v => { const row = (v.comments || []).find(c => c.id === ${firstQId}); return !!row && row.state === "answered"; }`, {timeout: 45000, interval: 150});
    must(answered.matched, 'FAQ smart answer did not complete: state=' + stateOf(answered.view, row => row.id === firstQId));
    const vN1 = answered.view;
    snap('smart_faq_answered', vN1);
    check('smart.faq_state', stateOf(vN1, row => row.id === firstQId) === 'answered', stateOf(vN1, row => row.id === firstQId));
    const timing1 = vN1.last_timing;
    check('smart.faq_timing', !!timing1 && timing1.event_id === firstQId && typeof timing1.pending_ms === 'number' && typeof timing1.review_ms === 'number' && typeof timing1.queue_ms === 'number' && typeof timing1.tts_pcm_ms === 'number' && typeof timing1.device_ms === 'number' && typeof timing1.terminal_ms === 'number', timing1);
    check('smart.faq_timing_nonnegative', !!timing1 && Object.entries(timing1).filter(([key]) => key !== 'event_id').every(([, value]) => typeof value === 'number' && value >= 0), timing1);
    await sleep(200);
    const vN1s = await status();
    check('smart.faq_voice_completed', vN1s.voice?.completed === true && vN1s.voice?.busy === false, vN1s.voice);
    const traceSoFar = fs.readFileSync(stderrPath, 'utf8').split(/\r?\n/).filter(line => line.startsWith('voice-check '));
    check('smart.faq_trace_stages', traceSoFar.some(line => line.includes(`event=${firstQId} stages=ReplyTiming`)), traceSoFar.filter(line => line.includes(`event=${firstQId}`)).slice(-4));
    check('smart.faq_trace_completed', traceSoFar.some(line => line.includes(`event=${firstQId} completed=true`)), traceSoFar.filter(line => line.includes(`event=${firstQId}`)).slice(-4));

    // Non-FAQ chat: with no text model configured the host must not park the
    // comment; it stages the operator refusal line and speaks it (ModelFallback).
    s2.write([env('Chat', 's-q3', {actor: actor('闲聊观众', 'u-503'), generation: 2, data: {content: '今天天气怎么样'}})]);
    const fallback = await waitInbox('model fallback spoken', 'v => { const row = (v.comments || []).find(c => c.content === "今天天气怎么样"); return !!row && row.state === "model_fallback"; }', {timeout: 70000, interval: 200});
    must(fallback.matched, 'fallback refusal not spoken: state=' + stateOf(fallback.view, row => row.content === '今天天气怎么样'));
    const vN2 = fallback.view;
    snap('smart_model_fallback', vN2);
    const fallbackRow = rowByContent(vN2, '今天天气怎么样');
    check('smart.fallback_state', fallbackRow?.state === 'model_fallback', fallbackRow?.state);
    const timing2 = vN2.last_timing;
    check('smart.fallback_timing', !!timing2 && timing2.event_id === fallbackRow.id && typeof timing2.pending_ms === 'number' && typeof timing2.review_ms === 'number' && typeof timing2.tts_pcm_ms === 'number' && typeof timing2.device_ms === 'number' && typeof timing2.terminal_ms === 'number', timing2);
    await sleep(200);
    const vN2s = await status();
    check('smart.fallback_voice_completed', vN2s.voice?.completed === true && vN2s.voice?.busy === false, vN2s.voice);
    const traceAfterFallback = fs.readFileSync(stderrPath, 'utf8').split(/\r?\n/).filter(line => line.startsWith('voice-check '));
    check('smart.fallback_trace_completed', traceAfterFallback.some(line => line.includes(`event=${fallbackRow.id} completed=true`)), traceAfterFallback.filter(line => line.includes(`event=${fallbackRow.id}`)).slice(-4));

    // Blocked word: the smart path disposes rule_blocked without speaking.
    s2.write([env('Chat', 's-q4', {actor: actor('广告观众', 'u-504'), generation: 2, data: {content: '加微信看广告'}})]);
    const blocked = await waitInbox('blocked word', 'v => { const row = (v.comments || []).find(c => c.content === "加微信看广告"); return !!row && row.state === "rule_blocked"; }', {timeout: 20000, interval: 150});
    must(blocked.matched, 'blocked word not disposed: state=' + stateOf(blocked.view, row => row.content === '加微信看广告'));
    const vN3 = blocked.view;
    snap('smart_rule_blocked', vN3);
    check('smart.blocked_state', stateOf(vN3, row => row.content === '加微信看广告') === 'rule_blocked', stateOf(vN3, row => row.content === '加微信看广告'));
    check('smart.blocked_no_speech', vN3.last_timing?.event_id === fallbackRow.id && vN3.voice?.busy !== true, {timing: vN3.last_timing, voice: vN3.voice});

    // ---------------------------------------------------------------- phase Q
    // Takeover: stops the in-flight voice, blocks new permits and disarms
    // automatic speech until the operator re-enables automation.
    s2.write([env('EnterRoom', 'm-enter-take', {actor: actor('接管测试', 'u-505'), generation: 2})]);
    const takeJoin = await waitInbox('takeover join row', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "接管测试")', {timeout: 5000, interval: 80});
    must(takeJoin.matched, 'takeover join row missing');
    const takeRow = rowByNickKind(takeJoin.view, '接管测试', 'join');
    const takePreview = await inboxRaw('preview_welcome', {id: takeRow.id});
    must(takePreview.ok, 'preview_welcome (takeover): ' + takePreview.error);
    const takeConfirm = await inboxRaw('confirm', {id: takePreview.value.review.id});
    must(takeConfirm.ok, 'confirm (takeover): ' + takeConfirm.error);
    check('takeover.confirm_busy', takeConfirm.value.voice?.busy === true, takeConfirm.value.voice);
    const takeReceipt = await call('live_safety', {action: 'takeover'});
    must(takeReceipt.ok, 'safety takeover: ' + takeReceipt.error);
    snap('takeover_receipt', takeReceipt.value);
    check('takeover.receipt', takeReceipt.value.takeover === true && takeReceipt.value.muted === false, takeReceipt.value);
    const takeDone = await waitInbox('takeover stopped voice', `v => { const row = (v.comments || []).find(c => c.id === ${takeRow.id}); return !!row && row.state === "playback_stopped" && v.voice && v.voice.busy === false; }`, {timeout: 15000, interval: 120});
    must(takeDone.matched, 'takeover did not stop in-flight voice');
    const vQ = takeDone.view;
    snap('takeover_stopped', vQ);
    check('takeover.playback_stopped', stateOf(vQ, row => row.id === takeRow.id) === 'playback_stopped' && vQ.voice?.completed === false, {state: stateOf(vQ, row => row.id === takeRow.id), voice: vQ.voice});
    check('takeover.flags', vQ.takeover === true && vQ.muted === false && vQ.auto_speak === false, {takeover: vQ.takeover, muted: vQ.muted, auto_speak: vQ.auto_speak});

    s2.write([env('EnterRoom', 'm-enter-take2', {actor: actor('接管拦截', 'u-506'), generation: 2})]);
    const take2Join = await waitInbox('takeover block join', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "接管拦截")', {timeout: 5000, interval: 80});
    must(take2Join.matched, 'takeover block join missing');
    const take2Row = rowByNickKind(take2Join.view, '接管拦截', 'join');
    const take2Preview = await inboxRaw('preview_welcome', {id: take2Row.id});
    must(take2Preview.ok, 'preview_welcome (takeover blocked): ' + take2Preview.error);
    const take2Confirm = await inboxRaw('confirm', {id: take2Preview.value.review.id});
    check('takeover.confirm_blocked', take2Confirm.ok === false && take2Confirm.error === 'BUSY', take2Confirm);
    const takeCleanup = await inboxRaw('configure_gifts', {giftPolicy: FILLER_POLICY, expectedRevision: 1});
    must(takeCleanup.ok, 'configure_gifts (takeover cleanup): ' + takeCleanup.error);
    check('takeover.blocked_row_reset', stateOf(takeCleanup.value, row => row.id === take2Row.id) === 'received', stateOf(takeCleanup.value, row => row.id === take2Row.id));

    // With takeover held, new chat is staged but never spoken.
    s2.write([env('Chat', 's-q5', {actor: actor('测试观众', 'u-507'), generation: 2, data: {content: '还能回复吗'}})]);
    const staged = await waitInbox('takeover suppresses speech', 'v => { const row = (v.comments || []).find(c => c.content === "还能回复吗"); return !!row && (row.state === "queued_review" || row.state === "candidate"); }', {timeout: 20000, interval: 150});
    must(staged.matched, 'staged candidate not observed under takeover: state=' + stateOf(staged.view, row => row.content === '还能回复吗'));
    await sleep(1200);
    const vQ2 = await status();
    snap('takeover_suppressed', vQ2);
    check('takeover.no_speech', vQ2.voice?.busy !== true && vQ2.last_timing?.event_id === fallbackRow.id, {voice: vQ2.voice, timing: vQ2.last_timing});

    // ---------------------------------------------------------------- phase R
    // Question displacement: a question may evict the newest plain chat when
    // the 16-slot queue is full (smart admission is armed, no auto speech).
    const voiceMode = await inboxOk('start_voice');
    check('displace.mode_switched', voiceMode.conversation === false && voiceMode.mixed === false && voiceMode.smart_review === false && voiceMode.auto_speak === false && voiceMode.voice_mode === true, {conversation: voiceMode.conversation, mixed: voiceMode.mixed, smart: voiceMode.smart_review});
    check('displace.review_cleared', ['received', 'expired'].includes(stateOf(voiceMode, row => row.content === '还能回复吗')), {state: stateOf(voiceMode, row => row.content === '还能回复吗')});
    const smartAgain = await inboxOk('enable_smart');
    check('displace.smart_rearmed', smartAgain.smart_review === true && smartAgain.auto_speak === false && smartAgain.takeover === false && smartAgain.muted === false, {smart: smartAgain.smart_review, auto_speak: smartAgain.auto_speak, takeover: smartAgain.takeover});
    const displaceBase = smartAgain.stream_stats;
    const dFill = [];
    for (let i = 1; i <= 16; i++) {
      dFill.push(env('Chat', `d-fill-${i}`, {actor: actor(`填充甲${i}`, `u-d${i}`), generation: 2, data: {content: `填充消息D${i}`}}));
    }
    dFill.push(env('Chat', 'd-q-1', {actor: actor('结尾观众', 'u-601'), generation: 2, data: {content: '最后一个问题？'}}));
    s2.write(dFill);
    const displaced = await waitInbox('question displaced row', 'v => { const row = (v.comments || []).find(c => c.content === "填充消息D16"); return !!row && row.state === "chat_displaced"; }', {timeout: 8000, interval: 100});
    must(displaced.matched, 'question displacement not observed: states=' + JSON.stringify(rowsOf(displaced.view).filter(row => row.content && row.content.startsWith('填充消息D')).map(row => [row.content, row.state])));
    const vR = displaced.view;
    snap('displaced', vR);
    const dDelta = statsDelta(displaceBase, vR.stream_stats);
    check('displace.counter', dDelta.displaced_chat === 1 && dDelta.dropped_chat === 0 && dDelta.dropped === 0, dDelta);
    check('displace.victim_state', stateOf(vR, row => row.content === '填充消息D16') === 'chat_displaced', stateOf(vR, row => row.content === '填充消息D16'));
    const dQuestion = rowByContent(vR, '最后一个问题？');
    check('displace.question_queued', !!dQuestion && ['pending', 'queued_review', 'candidate'].includes(dQuestion.state), dQuestion?.state);
    check('displace.filler_count', rowsOf(vR).filter(row => row.content && row.content.startsWith('填充消息D')).length === 16, {count: rowsOf(vR).filter(row => row.content && row.content.startsWith('填充消息D')).length});

    // ---------------------------------------------------------------- phase S
    // Stop: the bridge is closed, rows/review cleared and the director epoch is
    // invalidated; the bridge log records the final disconnect.
    const epochBeforeStop = takeReceipt.value.epoch;
    const stopCall = await call('live_stop', {});
    must(stopCall.ok, 'live_stop: ' + stopCall.error);
    await sleep(700);
    const vS = await status();
    snap('stopped', vS);
    check('stop.not_listening', vS.listening === false && vS.direct === false && vS.stream_connected === false && vS.stream_reconnecting === false && vS.stream_port === null, {listening: vS.listening, direct: vS.direct, connected: vS.stream_connected, port: vS.stream_port});
    check('stop.cleared', vS.comments.length === 0 && vS.review === null && vS.narration === null && vS.voice_mode === false, {rows: vS.comments.length, review: vS.review, voice_mode: vS.voice_mode});
    check('stop.flags_cleared', vS.smart_review === false && vS.auto_speak === false && vS.auto_gifts === false && vS.auto_welcome === false && vS.auto_follow === false && vS.auto_like === false, {smart: vS.smart_review});
    const postStopSafety = await call('live_safety', {action: 'mute'});
    must(postStopSafety.ok, 'safety after stop: ' + postStopSafety.error);
    check('stop.epoch_bumped', postStopSafety.value.epoch === epochBeforeStop + 1, {before: epochBeforeStop, after: postStopSafety.value.epoch});
    const closeWait = await (async () => {
      const deadline = now() + 4000;
      while (now() < deadline) {
        if (s2.closed >= 1) return true;
        await sleep(100);
      }
      return false;
    })();
    check('stop.server_saw_close', closeWait === true, {closed: s2.closed});
    const logFinal = fs.readFileSync(bridgeLogPath, 'utf8');
    check('stop.log_disconnected', logFinal.includes(`disconnected port ${port2}`), {tail: logFinal.split('\n').slice(-4)});

    // ---------------------------------------------------------------- summary
    const bridgeLog = fs.readFileSync(bridgeLogPath, 'utf8');
    const traceLines = fs.readFileSync(stderrPath, 'utf8').split(/\r?\n/).filter(line => line.startsWith('voice-check '));
    family.server = {s1: s1.summary(), s2: s2.summary()};
    family.bridgeLog = {path: bridgeLogPath, lines: bridgeLog.split('\n').filter(Boolean)};
    family.trace = {
      total: traceLines.length,
      stages: traceLines.filter(line => line.includes('stages=ReplyTiming')),
      completed: traceLines.filter(line => line.includes('completed=true')),
    };
    family.httpVersion = null;
    try {
      const version = await (await fetch(`http://127.0.0.1:${debugPort}/json/version`)).json();
      family.httpVersion = {browser: version.Browser ?? null};
    } catch {}

    await s1.stop().catch(() => {});
    await s2.stop().catch(() => {});
  } finally {
    if (cdp) cdp.close();
    try {
      execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], {stdio: 'ignore'});
    } catch {}
    await sleep(400);
    family.exit = exitInfo;
  }
}

let fencedError = null;
try {
  await main();
} catch (error) {
  fencedError = String(error?.stack || error);
  console.error('ERROR: ' + fencedError);
}
family.finishedAt = now();
const failed = checks.filter(entry => !entry.passed);
const result = {
  ok: failed.length === 0 && !fencedError,
  ...family,
  checks,
  failed,
  error: fencedError,
  snapshots,
};
fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
console.error(`[p3-bridge] ${result.ok ? 'ok' : 'FAIL'} checks=${checks.length} failed=${failed.length}`);
if (failed.length) console.error('failed: ' + failed.map(entry => entry.name).join(', '));
console.error('result: ' + path.join(out, 'result.json'));
process.exitCode = result.ok ? 0 : 1;
