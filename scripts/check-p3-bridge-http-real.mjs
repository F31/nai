#!/usr/bin/env node
// V6.1 live-director / live-interaction HTTP-ingress evidence on the real host.
//
// Starts the real `nai-workbench.exe` against an isolated data root,
// points the danmaku bridge at a loopback HTTP port through the real
// `configure_address` action (non-8796 port => HTTP listener mode,
// `direct=false`, `caps=null`), then drives POST /api/danmaku with synthetic
// comment and nai_v1 social payloads. This covers the HTTP ingress path that
// the subscription-mode script cannot reach: request validation, duplicate /
// scope / stale / capacity reasons, `remember_gifters` persistence into
// `workbench.chat.viewer_gift_memory`, priority welcome for remembered
// gifters and its survival across a real host restart.
//
// The injected events are synthetic test payloads, not comments from a real
// live room. This script never claims real-platform audience evidence.
//
// Writes <out>/result.json, <out>/activity.ndjson and
// <out>/exe.l1.stderr.log / <out>/exe.l2.stderr.log.
//
// Usage:
//   node scripts/check-p3-bridge-http-real.mjs --out target-windows/tmp/v61-p3-bridge-http-real
// Options:
//   --out <dir>       evidence dir (recreated fresh; default target-windows/tmp/v61-p3-bridge-http-real)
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
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p3-bridge-http-real'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-workbench.exe'));
const dataRoot = path.resolve(option('--data-root', path.join(out, 'data')));
const dbPath = path.join(dataRoot, 'nai.db');
const activityPath = path.join(out, 'activity.ndjson');

const now = () => Date.now();

fs.rmSync(out, {recursive: true, force: true});
fs.mkdirSync(out, {recursive: true});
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
// Short merge windows keep the auto-welcome stream under a minute.
const FILLER_POLICY = {
  ...DEFAULT_GIFT_POLICY,
  merge_secs: 1,
  welcome_secs: 1,
  follow_secs: 1,
  like_min: 2,
  like_secs: 2,
};
const MEMORY_KEY = 'workbench.chat.viewer_gift_memory';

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

// Raw HTTP so the script controls every header (Origin, Content-Type,
// Content-Length) the bridge validates on POST /api/danmaku.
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
      resolve({status, json, raw: buffer.slice(valueStart(buffer)), ...extra});
    };
    socket.setEncoding('utf8');
    socket.on('data', chunk => { buffer += chunk; });
    socket.on('end', () => finish());
    socket.on('close', () => finish());
    socket.on('error', error => finish({error: String(error?.code || error)}));
    socket.setTimeout(timeoutMs, () => finish({timeout: true}));
  });
}
function valueStart(buffer) {
  const i = buffer.indexOf('\r\n\r\n');
  return i < 0 ? 0 : i + 4;
}
function httpPost(payload, opts = {}) {
  const body = typeof payload === 'string' ? payload : JSON.stringify(payload);
  const headers = {
    'Content-Type': 'application/json',
    ...(opts.headers || {}),
  };
  const lines = [`${opts.method || 'POST'} ${opts.path || '/api/danmaku'} HTTP/1.1`, 'Host: 127.0.0.1'];
  for (const [name, value] of Object.entries(headers)) {
    if (value === null) continue;
    lines.push(`${name}: ${value}`);
  }
  if (opts.length !== null && headers['Content-Length'] === undefined) {
    lines.push(`Content-Length: ${Buffer.byteLength(body)}`);
  }
  const text = lines.join('\r\n') + '\r\n\r\n' + body;
  return rawHttp(text);
}
const okQueued = (res) => res.status === 200 && res.json?.ok === true && res.json?.queued === true && res.json?.reason === 'queued';
const okReason = (res) => res.status === 200 && res.json?.ok === true && res.json?.queued === false;
const badInvalid = (res) => res.status === 400 && res.json?.ok === false && res.json?.queued === false && res.json?.reason === 'invalid';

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
let httpPort = 0;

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
  // Host start-up holds the trial lock while importing; a bounded retry on the
  // transient BUSY keeps the initial post-launch read from aborting the run.
  const deadline = now() + 5000;
  for (;;) {
    const res = await inboxRaw('status');
    if (res.ok) return res.value;
    if (res.error !== 'BUSY' || now() >= deadline) must(false, `live_inbox status: ${res.error}`);
    await sleep(120);
  }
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
            if (samples.length > 400) samples.shift();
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
const rowByDisplay = (view, body, nick) => rowsOf(view).find(row => row.display && row.display.body === body && (nick === undefined || row.display.nick === nick));
const rowByNickKind = (view, nick, kind) => rowsOf(view).find(row => row.nick === nick && row.kind === kind);
const rowsByNickKind = (view, nick, kind) => rowsOf(view).filter(row => row.nick === nick && row.kind === kind);
function stateOf(view, predicate) {
  const row = rowsOf(view).find(predicate);
  return row ? row.state : null;
}

let host = null;
async function launchHost(label) {
  const debugPort = await freePort();
  const profileDir = path.join(out, `webview2-profile-${label}`);
  fs.mkdirSync(profileDir, {recursive: true});
  const stderrPath = path.join(out, `exe.${label}.stderr.log`);
  fs.writeFileSync(stderrPath, '', 'utf8');
  const extraArgs = (process.env.NAI_WEBVIEW2_EXTRA_ARGS || '').trim();
  const child = spawn(exe, ['--data-root', dataRoot], {
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      ...process.env,
      NAI_TRACE_VOICE: '1',
      WEBVIEW2_USER_DATA_FOLDER: profileDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${debugPort}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  if (child.stderr) child.stderr.on('data', chunk => fs.appendFileSync(stderrPath, chunk));
  const info = {label, child, debugPort, stderrPath, exitInfo: null, spawnedAt: now()};
  child.on('exit', (code, signal) => { info.exitInfo = {code, signal, at: now()}; });
  const target = await waitForTarget(debugPort, t => (t.url || '').includes('workbench'), 40000);
  cdp = await Cdp.connect(target.webSocketDebuggerUrl, 20000);
  await waitForShell(cdp, 30000);
  await sleep(600);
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
  await sleep(300);
}
function traceLines(label) {
  const p = path.join(out, `exe.${label}.stderr.log`);
  if (!fs.existsSync(p)) return [];
  return fs.readFileSync(p, 'utf8').split(/\r?\n/).filter(line => line.startsWith('voice-check '));
}
function completionCount(label) {
  return traceLines(label).filter(line => /event=\d+ completed=true/.test(line)).length;
}

function socialBase(eventId, opts = {}) {
  const event = {
    version: 1,
    source: 'danmaku',
    platform: '抖音',
    room: 'roomA',
    generation: 1,
    event_id: eventId,
    occurred_at_ms: now(),
    nick: '社交观众',
    uid: 's-1',
    kind: 'join',
  };
  return {...event, ...opts};
}
function joinEvent(eventId, opts = {}) {
  return socialBase(eventId, {kind: 'join', ...opts});
}
function giftEvent(eventId, opts = {}) {
  return socialBase(eventId, {kind: 'gift', gift_item: '小心心', gift_num: 1, gift_value: 5, settled: true, ...opts});
}
function chat(content, opts = {}) {
  const payload = {platform: '抖音', content, nick: opts.nick ?? '网络观众', uid: opts.uid ?? 'h-1'};
  if (opts.kind !== undefined) payload.kind = opts.kind;
  if (opts.room !== undefined) payload.room = opts.room;
  if (opts.generation !== undefined) payload.generation = opts.generation;
  return payload;
}

async function main() {
  const health = await ttsHealth();
  console.error(`[tts] ${health.ok ? 'ok' : 'FAIL'} ${JSON.stringify(health.detail ?? health.error)}`);
  must(health.ok, 'TTS service not healthy at http://127.0.0.1:8080/health');
  must(fs.existsSync(exe), 'executable missing: ' + exe);

  // --------------------------------------------------------------- launch L1
  await launchHost('l1');
  family.hosts = [];
  const l1TraceAtStart = completionCount('l1');

  // ---------------------------------------------------------------- phase 0
  // Configure a loopback HTTP address (non-8796 => HTTP listener, direct=false).
  const v0 = await status();
  snap('initial', v0);
  check('initial.address_default', v0.address === 'http://127.0.0.1:8796', {address: v0.address});
  check('initial.not_listening', v0.listening === false && v0.direct === false && v0.stream_caps === null, {listening: v0.listening, direct: v0.direct, caps: v0.stream_caps});
  check('initial.prefs_default', same(v0.conversation_preferences, DEFAULT_PREFS) && v0.conversation_revision === 0 && v0.gift_revision === 0, {prefs: v0.conversation_preferences, conv: v0.conversation_revision, gift: v0.gift_revision});
  check('initial.policy_default', same(v0.gift_policy, DEFAULT_GIFT_POLICY), v0.gift_policy);

  const badAddress = await inboxRaw('configure_address', {address: 'http://0.0.0.0:18080'});
  check('address.rejects_non_loopback', badAddress.ok === false && badAddress.error === 'BRIDGE_ADDRESS_INVALID', badAddress);
  httpPort = await freePort();
  while (httpPort === 8796) httpPort = await freePort();
  const httpUrl = `http://127.0.0.1:${httpPort}`;
  family.httpUrl = httpUrl;
  const configured = await inboxOk('configure_address', {address: httpUrl});
  snap('configured', configured);
  check('address.configured', configured.address === httpUrl && configured.listening === false && configured.direct === false, {address: configured.address});

  const started = await inboxOk('start_voice');
  snap('http_started', started);
  check('start.listening_http', started.listening === true && started.direct === false && started.voice_mode === true, {listening: started.listening, direct: started.direct, voice_mode: started.voice_mode});
  check('start.no_stream_fields', started.stream_connected === false && started.stream_reconnecting === false && started.stream_port === null && started.stream_caps === null && started.last_stream_event_ms === null, {connected: started.stream_connected, port: started.stream_port, caps: started.stream_caps});
  check('start.stream_stats_zero', started.stream_stats && started.stream_stats.connects === 0 && started.stream_stats.lines === 0 && started.stream_stats.parsed === 0, started.stream_stats);
  check('start.no_rows', started.comments.length === 0 && started.review === null && started.voice === null, {rows: started.comments.length});
  const activeAddress = await inboxRaw('configure_address', {address: `http://127.0.0.1:${httpPort + 1 > 65535 ? httpPort - 1 : httpPort + 1}`});
  check('address.locked_while_running', activeAddress.ok === false && activeAddress.error === 'BRIDGE_ADDRESS_ACTIVE', activeAddress);
  const bridgeLogExists = fs.existsSync(path.join(dataRoot, 'logs', 'danmaku-bridge.log'));
  check('http.no_bridge_log', bridgeLogExists === false || fs.readFileSync(path.join(dataRoot, 'logs', 'danmaku-bridge.log'), 'utf8').trim() === '', {bridgeLogExists});

  // ---------------------------------------------------------------- phase A
  // Request-level validation on POST /api/danmaku.
  const badOrigin = await httpPost({platform: '抖音', content: '跨域'}, {headers: {Origin: 'https://example.invalid'}});
  check('protocol.rejects_origin', badInvalid(badOrigin), badOrigin);
  const wrongPath = await httpPost({platform: '抖音', content: '旧路径'}, {path: '/api/events'});
  check('protocol.rejects_api_events_path', badInvalid(wrongPath), wrongPath);
  const queryPath = await httpPost({platform: '抖音', content: '带参'}, {path: '/api/danmaku?x=1'});
  check('protocol.rejects_query_path', badInvalid(queryPath), queryPath);
  const getMethod = await httpPost('', {method: 'GET', headers: {'Content-Type': 'application/json'}, length: null});
  check('protocol.rejects_get', badInvalid(getMethod), getMethod);
  const textPlain = await httpPost('{"platform":"抖音","content":"文本"}', {headers: {'Content-Type': 'text/plain'}});
  check('protocol.rejects_wrong_content_type', badInvalid(textPlain), textPlain);
  const noType = await httpPost('{"platform":"抖音","content":"无类型"}', {headers: {'Content-Type': null}});
  check('protocol.rejects_missing_content_type', badInvalid(noType), noType);
  const chunked = await httpPost('{"platform":"抖音","content":"分块"}', {headers: {'Transfer-Encoding': 'chunked'}, length: null});
  check('protocol.rejects_transfer_encoding', badInvalid(chunked), chunked);
  const malformed = await httpPost('{"platform":"抖音","content":');
  check('protocol.rejects_malformed_json', badInvalid(malformed), malformed);
  const emptyBody = await httpPost('');
  check('protocol.rejects_empty_body', badInvalid(emptyBody), emptyBody);
  // Declared Content-Length above the 8192-byte body limit is rejected from the
  // headers alone; sending no body avoids a TCP RST racing the 400 response.
  const oversized = await rawHttp('POST /api/danmaku HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 20000\r\n\r\n');
  check('protocol.rejects_oversized_content_length', badInvalid(oversized), oversized);
  const wrongType = await httpPost({platform: '抖音', content: '类型错', generation: 'one'});
  check('protocol.rejects_wrong_field_type', badInvalid(wrongType), wrongType);

  const validChat = await httpPost(chat('HTTP 你好', {nick: '网络观众', uid: 'h-1'}));
  check('chat.queued', okQueued(validChat), validChat);
  const dupChat = await httpPost(chat('HTTP 你好', {nick: '网络观众', uid: 'h-1'}));
  check('chat.duplicate', okReason(dupChat) && dupChat.json.reason === 'duplicate', dupChat);
  const dupOtherUid = await httpPost(chat('HTTP 你好', {nick: '网络观众乙', uid: 'h-1b'}));
  check('chat.same_content_other_uid_queued', okQueued(dupOtherUid), dupOtherUid);
  const kindChat = await httpPost(chat('显式聊天类型', {nick: '类型观众', uid: 'h-2', kind: 'chat'}));
  check('chat.kind_chat_accepted', okQueued(kindChat), kindChat);
  const kindComment = await httpPost(chat('评论类型', {nick: '评论观众', uid: 'h-3', kind: 'comment'}));
  check('chat.kind_comment_accepted', okQueued(kindComment), kindComment);
  const kindGiftAsChat = await httpPost(chat('伪礼物', {nick: '伪礼物观众', uid: 'h-4', kind: 'gift'}));
  check('chat.kind_gift_filtered', okReason(kindGiftAsChat) && kindGiftAsChat.json.reason === 'filtered', kindGiftAsChat);
  const emptyContent = await httpPost(chat('   ', {nick: '空内容', uid: 'h-5'}));
  check('chat.empty_content_filtered', okReason(emptyContent) && emptyContent.json.reason === 'filtered', emptyContent);
  const longContent = await httpPost(chat('长'.repeat(257), {nick: '超长', uid: 'h-6'}));
  check('chat.over_256_filtered', okReason(longContent) && longContent.json.reason === 'filtered', longContent);
  const maxContent = await httpPost(chat('限'.repeat(256), {nick: '上限', uid: 'h-7'}));
  check('chat.at_256_accepted', okQueued(maxContent), maxContent);
  const controlContent = await httpPost({platform: '抖音', content: '控制\u0001字符', nick: '控制观众', uid: 'h-8'});
  check('chat.control_char_filtered', okReason(controlContent) && controlContent.json.reason === 'filtered', controlContent);
  const longNick = await httpPost(chat('昵称过长', {nick: '名'.repeat(65), uid: 'h-9'}));
  check('chat.long_nick_filtered', okReason(longNick) && longNick.json.reason === 'filtered', longNick);
  const roomOnly = await httpPost(chat('缺代次', {nick: '缺代次观众', uid: 'h-10', room: 'roomA'}));
  check('chat.room_without_generation_filtered', okReason(roomOnly) && roomOnly.json.reason === 'filtered', roomOnly);
  const zeroGeneration = await httpPost(chat('零代次', {nick: '零代次观众', uid: 'h-11', room: 'roomA', generation: 0}));
  check('chat.generation_zero_filtered', okReason(zeroGeneration) && zeroGeneration.json.reason === 'filtered', zeroGeneration);
  const badRoom = await httpPost(chat('坏房间', {nick: '坏房间观众', uid: 'h-12', room: 'room A', generation: 1}));
  check('chat.invalid_room_token_filtered', okReason(badRoom) && badRoom.json.reason === 'filtered', badRoom);
  const scopedChat = await httpPost(chat('带房间聊天', {nick: '房间观众', uid: 'h-13', room: 'roomA', generation: 1}));
  check('chat.scoped_queued', okQueued(scopedChat), scopedChat);
  const plainChat = await httpPost(chat('无房间聊天', {nick: '散客', uid: 'h-14'}));
  check('chat.unscoped_queued', okQueued(plainChat), plainChat);

  const vA = await status();
  snap('http_matrix', vA);
  check('chat.rows_created', rowsOf(vA).length === 7, {rows: rowsOf(vA).length});
  const chatRow = rowByContent(vA, 'HTTP 你好');
  check('chat.row_shape', !!chatRow && chatRow.state === 'pending' && chatRow.content === 'HTTP 你好' && chatRow.nick === '网络观众' && typeof chatRow.id === 'number', chatRow);
  check('chat.http_rows_have_display', !!chatRow && chatRow.display?.platform === '抖音' && chatRow.display?.kind === 'Chat' && chatRow.display?.body === 'HTTP 你好' && chatRow.display?.nick === '网络观众' && chatRow.display?.uid === undefined && chatRow.uid === undefined && vA.comments.every(row => row.display?.platform === '抖音' && row.display?.kind === 'Chat' && typeof row.display?.body === 'string'), {rows: vA.comments.length, displays: vA.comments.filter(row => row.display !== undefined).length, first: chatRow?.display});
  check('chat.stats_untouched', vA.stream_stats && vA.stream_stats.lines === 0 && vA.stream_stats.parsed === 0 && vA.stream_stats.filtered === 0 && vA.stream_stats.dropped === 0, vA.stream_stats);

  // ---------------------------------------------------------------- phase B
  // nai_v1 social payloads: join/gift validation, stale/duplicate/scope,
  // previous_activity aggregation and capacity limits.
  const join1 = await httpPost(joinEvent('b-join-1', {uid: 's-1', nick: '社交观众'}));
  check('social.join_queued', okQueued(join1), join1);
  const join1Dup = await httpPost(joinEvent('b-join-1', {uid: 's-1', nick: '社交观众'}));
  check('social.join_duplicate', okReason(join1Dup) && join1Dup.json.reason === 'duplicate', join1Dup);
  const socialRejects = [
    ['version', joinEvent('b-bad-version', {version: 2})],
    ['source', joinEvent('b-bad-source', {source: 'other'})],
    ['platform', joinEvent('b-bad-platform', {platform: '快手'})],
    ['room_token', joinEvent('b-bad-room', {room: 'room A'})],
    ['event_id_token', joinEvent('b-bad-id', {event_id: 'bad id'})],
    ['generation_zero', joinEvent('b-bad-gen', {generation: 0})],
    ['nick_blank', joinEvent('b-bad-nick', {nick: '   '})],
    ['kind_follow', socialBase('b-bad-follow', {kind: 'follow'})],
    ['kind_like', socialBase('b-bad-like', {kind: 'like'})],
    ['gift_raw', socialBase('b-bad-raw', {kind: 'gift', gift_item: '小心心', gift_num: 1, settled: false})],
    ['gift_unsettled_missing', socialBase('b-bad-nosettle', {kind: 'gift', gift_item: '小心心', gift_num: 1})],
    ['gift_missing_item', socialBase('b-bad-noitem', {kind: 'gift', gift_num: 1, settled: true})],
    ['gift_missing_num', socialBase('b-bad-nonum', {kind: 'gift', gift_item: '小心心', settled: true})],
    ['gift_zero_num', socialBase('b-bad-zeronum', {kind: 'gift', gift_item: '小心心', gift_num: 0, settled: true})],
  ];
  for (const [name, payload] of socialRejects) {
    const res = await httpPost(payload);
    check(`social.reject_${name}`, okReason(res) && res.json.reason === 'filtered', res);
  }
  const staleOld = await httpPost(socialBase('b-stale-old', {occurred_at_ms: now() - 31000}));
  check('social.stale_old', okReason(staleOld) && staleOld.json.reason === 'stale', staleOld);
  const staleFuture = await httpPost(socialBase('b-stale-future', {occurred_at_ms: now() + 60000}));
  check('social.stale_future', okReason(staleFuture) && staleFuture.json.reason === 'stale', staleFuture);
  const staleZero = await httpPost(socialBase('b-stale-zero', {occurred_at_ms: 0}));
  check('social.stale_zero', okReason(staleZero) && staleZero.json.reason === 'stale', staleZero);
  const socialUnknown = await httpPost({...joinEvent('b-unknown-field'), extra: 1});
  check('social.rejects_unknown_field', badInvalid(socialUnknown), socialUnknown);
  const scopeSocial = await httpPost(joinEvent('b-scope-other', {room: 'roomB'}));
  check('social.scope_mismatch', okReason(scopeSocial) && scopeSocial.json.reason === 'scope_mismatch', scopeSocial);
  const scopeChat = await httpPost(chat('跨房聊天', {nick: '跨房观众', uid: 'h-15', room: 'roomB', generation: 1}));
  check('chat.scope_mismatch', okReason(scopeChat) && scopeChat.json.reason === 'scope_mismatch', scopeChat);

  const paidGift = await httpPost(socialBase('b-gift-1', {kind: 'gift', uid: 's-1', nick: '社交观众', gift_item: '小心心', gift_num: 2, gift_value: 10, settled: true}));
  check('social.gift_queued', okQueued(paidGift), paidGift);
  const historyChat = await httpPost(chat('带历史聊天', {nick: '社交观众', uid: 's-1', room: 'roomA', generation: 1}));
  check('social.history_chat_queued', okQueued(historyChat), historyChat);
  const vB1 = await status();
  snap('social_rows', vB1);
  const joinRow = rowByNickKind(vB1, '社交观众', 'join');
  check('social.join_row', !!joinRow && joinRow.state === 'received' && joinRow.kind === 'join' && joinRow.content === '' && joinRow.display?.platform === '抖音' && joinRow.display?.kind === 'EnterRoom' && joinRow.display?.body === '进入直播间' && joinRow.display?.nick === '社交观众' && joinRow.display?.uid === undefined, joinRow);
  const giftRow = rowByNickKind(vB1, '社交观众', 'gift');
  check('social.gift_row', !!giftRow && giftRow.state === 'received' && giftRow.gift_item === '小心心' && giftRow.gift_num === 2 && giftRow.gift_value === 10 && giftRow.display?.platform === '抖音' && giftRow.display?.kind === 'Gift' && giftRow.display?.body === '送出 小心心 × 2（10 钻）' && giftRow.display?.nick === '社交观众' && giftRow.display?.uid === undefined, giftRow);
  check('social.gift_previous_activity', giftRow?.previous_activity?.joins === 1 && (giftRow?.previous_activity?.gifts ?? 0) === 0, giftRow?.previous_activity);
  const historyRow = rowByContent(vB1, '带历史聊天');
  check('social.chat_previous_activity', historyRow?.previous_activity?.joins === 1 && historyRow?.previous_activity?.gifts === 1 && historyRow?.previous_activity?.gift_units === 2, historyRow?.previous_activity);
  check('social.uid_hidden_in_rows', giftRow && giftRow.uid === undefined && historyRow && historyRow.uid === undefined, {giftUid: giftRow?.uid, chatUid: historyRow?.uid});
  const giftRawDisplay = await httpPost(socialBase('b-gift-raw-display', {kind: 'gift', uid: 's-2', nick: '未结算观众', gift_item: '星光棒', gift_num: 99, gift_value: 999999999, settled: true}));
  check('social.gift_large_value_queued', okQueued(giftRawDisplay), giftRawDisplay);
  const vB2 = await status();
  const largeRow = rowByNickKind(vB2, '未结算观众', 'gift');
  check('social.gift_value_over_cap_dropped', !!largeRow && largeRow.gift_value === undefined && largeRow.gift_item === '星光棒' && largeRow.gift_num === 99 && largeRow.display?.kind === 'Gift' && largeRow.display?.body === '送出 星光棒 × 99' && largeRow.display?.uid === undefined, largeRow);

  // Reset the queue and test capacity limits on a fresh bridge.
  await inboxOk('stop');
  await sleep(200);
  const fresh1 = await inboxOk('start_voice');
  check('capacity.fresh_bridge', fresh1.listening === true && fresh1.direct === false && fresh1.comments.length === 0, {listening: fresh1.listening, rows: fresh1.comments.length});
  for (let i = 1; i <= 8; i++) {
    const res = await httpPost(joinEvent(`b-cap-join-${i}`, {uid: `c-${i}`, nick: `容量观众${i}`}));
    check(`capacity.social_${i}_queued`, okQueued(res), res);
  }
  const socialFull = await httpPost(joinEvent('b-cap-join-9', {uid: 'c-9', nick: '容量观众9'}));
  check('capacity.ninth_social_full', okReason(socialFull) && socialFull.json.reason === 'full', socialFull);
  const chatAfterSocial = await httpPost(chat('社交满后聊天', {nick: '聊天观众', uid: 'c-chat'}));
  check('capacity.chat_queued_after_social_full', okQueued(chatAfterSocial), chatAfterSocial);
  for (let i = 1; i <= 7; i++) {
    const res = await httpPost(chat(`容量聊天${i}`, {nick: `聊天观众${i}`, uid: `c-chat-${i}`}));
    check(`capacity.chat_${i}_queued`, okQueued(res), res);
  }
  const chatFull = await httpPost(chat('第17条聊天', {nick: '溢出观众', uid: 'c-overflow'}));
  check('capacity.seventeenth_chat_full', okReason(chatFull) && chatFull.json.reason === 'full', chatFull);
  const joinAtFull = await httpPost(joinEvent('b-cap-join-x', {uid: 'c-x', nick: '满队进房'}));
  check('capacity.join_at_16_full', okReason(joinAtFull) && joinAtFull.json.reason === 'full', joinAtFull);
  const questionAtFull = await httpPost(chat('满队问句？', {nick: '问句观众', uid: 'c-q'}));
  check('capacity.question_full_no_displace', okReason(questionAtFull) && questionAtFull.json.reason === 'full', questionAtFull);
  const vB3 = await status();
  snap('capacity_full', vB3);
  check('capacity.pending_rows', rowsOf(vB3).filter(row => row.state === 'pending' || (row.state === 'received' && row.kind)).length === 16, {rows: rowsOf(vB3).length});
  check('capacity.no_chat_full_rows', rowsOf(vB3).every(row => row.state !== 'chat_full' && row.state !== 'chat_displaced'), {states: rowsOf(vB3).map(row => row.state)});
  check('capacity.stats_still_zero', vB3.stream_stats && vB3.stream_stats.displaced_chat === 0 && vB3.stream_stats.dropped === 0 && vB3.stream_stats.lines === 0, vB3.stream_stats);

  // ---------------------------------------------------------------- phase C
  // remember_gifters: opt-in, settled gift fact -> persisted hashed memory,
  // priority/non-merged welcome for a remembered gifter, cross-restart check.
  await inboxOk('stop');
  const prefsBefore = await status();
  const p0 = prefsBefore.conversation_preferences;
  const convSaved = await inboxRaw('configure_conversation', {conversationPreferences: {...p0, remember_gifters: true}, expectedRevision: 0});
  must(convSaved.ok, 'configure_conversation: ' + convSaved.error);
  const pc = convSaved.value;
  check('memory.prefs_saved', pc.conversation_revision === 1 && pc.conversation_preferences.remember_gifters === true && pc.conversation_preferences.mode === p0.mode && pc.conversation_preferences.speak_refusal === true, {revision: pc.conversation_revision, prefs: pc.conversation_preferences});
  const giftSaved = await inboxRaw('configure_gifts', {giftPolicy: FILLER_POLICY, expectedRevision: 0});
  must(giftSaved.ok, 'configure_gifts: ' + giftSaved.error);
  const gs = giftSaved.value;
  check('memory.policy_saved', gs.gift_revision === 1 && same(gs.gift_policy, FILLER_POLICY), {revision: gs.gift_revision});
  check('memory.empty_before_gift', (() => {
    try {
      return readSetting(MEMORY_KEY) === null;
    } catch {
      return false;
    }
  })(), 'no memory setting before opt-in gift');

  await inboxOk('start_voice');
  const autoW = await inboxOk('enable_auto_welcome');
  check('memory.auto_welcome_on', autoW.auto_welcome === true && autoW.auto_gifts === false && autoW.voice_mode === true && autoW.direct === false, {welcome: autoW.auto_welcome, gifts: autoW.auto_gifts});

  const giftAt = now();
  const memoryGift = await httpPost(giftEvent('m-gift-r', {uid: 'u-remember', nick: '送礼常客', occurred_at_ms: giftAt, gift_item: '小心心', gift_num: 1, gift_value: 5}));
  check('memory.gift_queued', okQueued(memoryGift), memoryGift);
  const memoryRowWait = await waitInbox('remembered gift row', 'v => (v.comments || []).some(c => c.kind === "gift" && c.nick === "送礼常客")', {timeout: 5000, interval: 80});
  must(memoryRowWait.matched, 'remembered gift row missing');
  await sleep(600);
  const expectedKey = viewerKey('roomA', 'u-remember');
  const memoryWait = await waitSetting(MEMORY_KEY, value => !!value && Object.prototype.hasOwnProperty.call(value.parsed, expectedKey), 8000);
  must(memoryWait.matched, 'viewer gift memory was not persisted: ' + JSON.stringify(memoryWait) .slice(0, 400));
  const memoryStored = memoryWait.value;
  family.memory = {key: expectedKey, storedAt: memoryStored.parsed[expectedKey], occurred_ms: giftAt, updated_at: memoryStored.updated_at};
  check('memory.setting_persisted', memoryStored.parsed[expectedKey] === giftAt, {stored: memoryStored.parsed[expectedKey], occurred: giftAt});
  check('memory.raw_is_hashed_only', !memoryStored.raw.includes('u-remember') && !memoryStored.raw.includes('roomA') && !memoryStored.raw.includes('送礼常客'), {raw: memoryStored.raw.slice(0, 160)});
  check('memory.keys_are_hex64', Object.keys(memoryStored.parsed).every(k => /^[0-9a-f]{64}$/.test(k)), Object.keys(memoryStored.parsed).length);

  // Priority pair: remembered gifter R + plain viewer S join together.
  const pairGiftAtStart = completionCount('l1');
  const pairJoinAt = now();
  const joinR = await httpPost(joinEvent('m-join-r', {uid: 'u-remember', nick: '送礼常客'}));
  const joinS = await httpPost(joinEvent('m-join-s', {uid: 'u-other', nick: '普通观众'}));
  check('priority.joins_queued', okQueued(joinR) && okQueued(joinS), {r: joinR.json, s: joinS.json});
  const pairSeen = await waitInbox('priority pair rows', 'v => (v.comments || []).filter(c => c.kind === "join" && (c.nick === "送礼常客" || c.nick === "普通观众")).length >= 2', {timeout: 6000, interval: 100});
  must(pairSeen.matched, 'priority pair rows missing');
  const rId = rowByNickKind(pairSeen.view, '送礼常客', 'join').id;
  const sId = rowByNickKind(pairSeen.view, '普通观众', 'join').id;
  const prioritySample = `v => { const rows = v.comments || []; const r = rows.find(c => c.id === ${rId}); const s = rows.find(c => c.id === ${sId}); return [r ? r.state : null, s ? s.state : null, v.voice ? v.voice.busy === true : false]; }`;
  const priorityIntermediate = await waitInbox('remembered gifter welcomed first', `v => { const rows = v.comments || []; const r = rows.find(c => c.id === ${rId}); const s = rows.find(c => c.id === ${sId}); return !!r && r.state === "welcomed" && !!s && s.state !== "welcomed"; }`, {timeout: 25000, interval: 100, sample: prioritySample});
  check('priority.remembered_welcomed_alone_first', priorityIntermediate.matched === true, {samples: priorityIntermediate.samples.slice(0, 12)});
  const priorityDone = await waitInbox('both priority pair welcomed', `v => { const rows = v.comments || []; const r = rows.find(c => c.id === ${rId}); const s = rows.find(c => c.id === ${sId}); return !!r && r.state === "welcomed" && !!s && s.state === "welcomed"; }`, {timeout: 40000, interval: 150, sample: prioritySample});
  must(priorityDone.matched, 'priority pair did not both complete: ' + JSON.stringify(priorityDone.samples.slice(-3)));
  await sleep(400);
  const pairCompletions = completionCount('l1') - pairGiftAtStart;
  const priorityDoneStatus = await status();
  snap('priority_done', priorityDoneStatus);
  check('priority.two_separate_voices', pairCompletions === 2, {completions: pairCompletions});
  const giftRowStill = rowByNickKind(priorityDoneStatus, '送礼常客', 'gift');
  check('priority.gift_row_untouched_by_welcome', giftRowStill?.state === 'received', giftRowStill?.state);

  // Same-UID 10-minute greeting cooldown: while auto_welcome is still on, the
  // already-greeted UID is skipped while a fresh UID is still greeted.
  const cooldownBase = completionCount('l1');
  const repeatAuto = await httpPost(joinEvent('m-join-r2', {uid: 'u-remember', nick: '送礼常客'}));
  const freshAuto = await httpPost(joinEvent('m-join-fresh', {uid: 'u-fresh-1', nick: '新鲜观众'}));
  check('cooldown.joins_queued', okQueued(repeatAuto) && okQueued(freshAuto), {repeat: repeatAuto.json, fresh: freshAuto.json});
  const cooldownSeen = await waitInbox('cooldown pair rows', 'v => (v.comments || []).some(c => c.kind === "join" && c.nick === "新鲜观众") && (v.comments || []).filter(c => c.kind === "join" && c.nick === "送礼常客").length >= 2', {timeout: 6000, interval: 100});
  must(cooldownSeen.matched, 'cooldown pair rows missing');
  const autoRepeatRow = rowsByNickKind(cooldownSeen.view, '送礼常客', 'join').find(row => row.id !== rId);
  const freshRow = rowByNickKind(cooldownSeen.view, '新鲜观众', 'join');
  const cooldownSample = `v => { const rows = v.comments || []; const r = rows.find(c => c.id === ${autoRepeatRow.id}); const f = rows.find(c => c.id === ${freshRow.id}); return [r ? r.state : null, f ? f.state : null, v.voice ? v.voice.busy === true : false]; }`;
  const freshWelcomed = await waitInbox('fresh uid welcomed while repeat uid cooling', `v => { const rows = v.comments || []; const f = rows.find(c => c.id === ${freshRow.id}); return !!f && f.state === "welcomed"; }`, {timeout: 30000, interval: 120, sample: cooldownSample});
  check('cooldown.fresh_uid_welcomed', freshWelcomed.matched === true, {samples: freshWelcomed.samples.slice(-6)});
  await sleep(500);
  const cooldownDone = await status();
  snap('cooldown_done', cooldownDone);
  check('cooldown.repeat_uid_not_auto_welcomed', stateOf(cooldownDone, row => row.id === autoRepeatRow.id) === 'received', {repeat: stateOf(cooldownDone, row => row.id === autoRepeatRow.id), samples: freshWelcomed.samples.slice(-4)});
  check('cooldown.single_auto_voice', completionCount('l1') - cooldownBase === 1, {completions: completionCount('l1') - cooldownBase});

  // Manual operator preview stays available for a cooling UID (explicit human
  // exception); the preview is cleared by re-applying the same gift policy.
  await inboxOk('disable_auto_welcome');
  const repeatJoin = await httpPost(joinEvent('m-join-r3', {uid: 'u-remember', nick: '送礼常客'}));
  check('cooldown.repeat_join_accepted', okQueued(repeatJoin), repeatJoin);
  const repeatSeen = await waitInbox('repeat join row', `v => (v.comments || []).filter(c => c.kind === "join" && c.nick === "送礼常客").length >= 3`, {timeout: 5000, interval: 80});
  must(repeatSeen.matched, 'repeat join row missing');
  const repeatRow = rowsByNickKind(repeatSeen.view, '送礼常客', 'join').find(row => row.id !== rId && row.id !== autoRepeatRow.id);
  const repeatPreview = await inboxRaw('preview_welcome', {id: repeatRow.id});
  check('cooldown.manual_review_exception_previewable', repeatPreview.ok === true && repeatPreview.value.review?.welcome === true && repeatPreview.value.review?.answer === '欢迎送礼常客进入直播间！', repeatPreview.ok ? repeatPreview.value.review?.answer : repeatPreview.error);
  family.cooldownProbe = {
    repeatEventId: 'm-join-r2', sameUid: true, queued: okQueued(repeatAuto),
    autoSkipped: stateOf(cooldownDone, row => row.id === autoRepeatRow.id) === 'received',
    freshEventId: 'm-join-fresh', freshWelcomed: freshWelcomed.matched === true,
    manualEventId: 'm-join-r3', manualPreviewable: repeatPreview.ok === true,
    observedSecondsAfterFirstWelcome: Math.round((now() - pairJoinAt) / 1000),
  };
  const cleared = await inboxOk('configure_gifts', {giftPolicy: FILLER_POLICY, expectedRevision: 1});
  check('cooldown.preview_cleared_by_same_policy', cleared.review === null && cleared.gift_revision === 1, {review: cleared.review, revision: cleared.gift_revision});

  // Plain pair: two non-remembered viewers joining together merge into one welcome.
  await inboxOk('stop');
  await sleep(200);
  await inboxOk('start_voice');
  const autoW2 = await inboxOk('enable_auto_welcome');
  check('merge.auto_welcome_on', autoW2.auto_welcome === true && autoW2.listening === true, {welcome: autoW2.auto_welcome});
  const mergeBase = completionCount('l1');
  const jp1 = await httpPost(joinEvent('m-join-p1', {uid: 'u-plain-1', nick: '普通甲'}));
  const jp2 = await httpPost(joinEvent('m-join-p2', {uid: 'u-plain-2', nick: '普通乙'}));
  check('merge.joins_queued', okQueued(jp1) && okQueued(jp2), {a: jp1.json, b: jp2.json});
  const mergeSeen = await waitInbox('merge pair rows', 'v => (v.comments || []).filter(c => c.kind === "join" && (c.nick === "普通甲" || c.nick === "普通乙")).length >= 2', {timeout: 6000, interval: 100});
  must(mergeSeen.matched, 'merge pair rows missing');
  const p1Id = rowByNickKind(mergeSeen.view, '普通甲', 'join').id;
  const p2Id = rowByNickKind(mergeSeen.view, '普通乙', 'join').id;
  await sleep(350);
  const heldView = await status();
  check('merge.window_holds', stateOf(heldView, row => row.id === p1Id) === 'received' && stateOf(heldView, row => row.id === p2Id) === 'received' && heldView.voice?.busy !== true, {p1: stateOf(heldView, row => row.id === p1Id), p2: stateOf(heldView, row => row.id === p2Id), voice: heldView.voice});
  const mergeSample = `v => { const rows = v.comments || []; const a = rows.find(c => c.id === ${p1Id}); const b = rows.find(c => c.id === ${p2Id}); return [a ? a.state : null, b ? b.state : null, v.voice ? v.voice.busy === true : false]; }`;
  const mergeDone = await waitInbox('plain pair merged', `v => { const rows = v.comments || []; const a = rows.find(c => c.id === ${p1Id}); const b = rows.find(c => c.id === ${p2Id}); return !!a && a.state === "welcomed" && !!b && b.state === "welcomed"; }`, {timeout: 30000, interval: 120, sample: mergeSample});
  must(mergeDone.matched, 'plain pair did not complete: ' + JSON.stringify(mergeDone.samples.slice(-3)));
  await sleep(400);
  const mergeCompletions = completionCount('l1') - mergeBase;
  const vC = await status();
  snap('merge_done', vC);
  check('merge.one_voice_for_pair', mergeCompletions === 1, {completions: mergeCompletions});
  check('merge.no_single_welcomed_sample', mergeDone.samples.every(sample => !((sample.s[0] === 'welcomed') !== (sample.s[1] === 'welcomed'))), mergeDone.samples.slice(0, 8));
  check('merge.states_final', stateOf(vC, row => row.id === p1Id) === 'welcomed' && stateOf(vC, row => row.id === p2Id) === 'welcomed', {p1: stateOf(vC, row => row.id === p1Id), p2: stateOf(vC, row => row.id === p2Id)});

  const stopL1 = await call('live_stop', {});
  must(stopL1.ok, 'live_stop: ' + stopL1.error);
  const stopped = await status();
  snap('stopped_l1', stopped);
  check('stop.listening_off', stopped.listening === false && stopped.direct === false && stopped.comments.length === 0 && stopped.voice_mode === false, {listening: stopped.listening, rows: stopped.comments.length});

  family.l1 = {stderr: host.stderrPath, traceLines: traceLines('l1').length, completions: completionCount('l1')};
  const l1 = host;
  await killHost(l1);
  family.l1.exit = l1.exitInfo;

  // --------------------------------------------------------------- launch L2
  // Restart the real host on the same isolated root: the configured address,
  // revisions and hashed gift memory must persist and still prioritize R.
  await launchHost('l2');
  const v0b = await status();
  snap('l2_initial', v0b);
  check('restart.address_persisted', v0b.address === httpUrl && v0b.listening === false && v0b.direct === false, {address: v0b.address});
  check('restart.prefs_persisted', v0b.conversation_preferences?.remember_gifters === true && v0b.conversation_revision === 1, {prefs: v0b.conversation_preferences?.remember_gifters, conv: v0b.conversation_revision});
  check('restart.policy_persisted', v0b.gift_revision === 1 && same(v0b.gift_policy, FILLER_POLICY), {revision: v0b.gift_revision});
  const memoryAfterRestart = (() => {
    try {
      return readSetting(MEMORY_KEY);
    } catch {
      return null;
    }
  })();
  check('restart.memory_setting_kept', !!memoryAfterRestart && memoryAfterRestart.parsed[expectedKey] === giftAt, {stored: memoryAfterRestart?.parsed?.[expectedKey]});

  const started2 = await inboxOk('start_voice');
  check('restart.http_listening', started2.listening === true && started2.direct === false && started2.address === httpUrl && started2.comments.length === 0, {listening: started2.listening, address: started2.address});
  const autoW3 = await inboxOk('enable_auto_welcome');
  check('restart.auto_welcome_on', autoW3.auto_welcome === true, {welcome: autoW3.auto_welcome});
  const l2Base = completionCount('l2');
  const jr2 = await httpPost(joinEvent('r2-join-r', {uid: 'u-remember', nick: '送礼常客'}));
  const jr3 = await httpPost(joinEvent('r2-join-s', {uid: 'u-other-2', nick: '重启陌生观众'}));
  check('restart.joins_queued', okQueued(jr2) && okQueued(jr3), {a: jr2.json, b: jr3.json});
  const restartSeen = await waitInbox('restart pair rows', 'v => (v.comments || []).filter(c => c.kind === "join" && (c.nick === "送礼常客" || c.nick === "重启陌生观众")).length >= 2', {timeout: 6000, interval: 100});
  must(restartSeen.matched, 'restart pair rows missing');
  const rrId = rowByNickKind(restartSeen.view, '送礼常客', 'join').id;
  const rsId = rowByNickKind(restartSeen.view, '重启陌生观众', 'join').id;
  const restartSample = `v => { const rows = v.comments || []; const r = rows.find(c => c.id === ${rrId}); const s = rows.find(c => c.id === ${rsId}); return [r ? r.state : null, s ? s.state : null, v.voice ? v.voice.busy === true : false]; }`;
  const restartIntermediate = await waitInbox('persisted gifter welcomed first', `v => { const rows = v.comments || []; const r = rows.find(c => c.id === ${rrId}); const s = rows.find(c => c.id === ${rsId}); return !!r && r.state === "welcomed" && !!s && s.state !== "welcomed"; }`, {timeout: 25000, interval: 100, sample: restartSample});
  check('restart.remembered_welcomed_alone_first', restartIntermediate.matched === true, {samples: restartIntermediate.samples.slice(0, 10)});
  const restartDone = await waitInbox('restart pair both welcomed', `v => { const rows = v.comments || []; const r = rows.find(c => c.id === ${rrId}); const s = rows.find(c => c.id === ${rsId}); return !!r && r.state === "welcomed" && !!s && s.state === "welcomed"; }`, {timeout: 40000, interval: 150, sample: restartSample});
  must(restartDone.matched, 'restart pair did not complete: ' + JSON.stringify(restartDone.samples.slice(-3)));
  await sleep(400);
  const restartCompletions = completionCount('l2') - l2Base;
  snap('restart_done', await status());
  check('restart.two_separate_voices', restartCompletions === 2, {completions: restartCompletions});
  const memoryAfterL2 = (() => {
    try {
      return readSetting(MEMORY_KEY);
    } catch {
      return null;
    }
  })();
  check('restart.memory_unchanged_by_welcome', !!memoryAfterL2 && same(memoryAfterL2.parsed, memoryAfterRestart.parsed), {keys: Object.keys(memoryAfterL2?.parsed || {}).length});

  const stopL2 = await call('live_stop', {});
  must(stopL2.ok, 'live_stop l2: ' + stopL2.error);
  const stopped2 = await status();
  check('restart.stop_clears', stopped2.listening === false && stopped2.comments.length === 0 && stopped2.voice_mode === false, {listening: stopped2.listening, rows: stopped2.comments.length});

  family.l2 = {stderr: host.stderrPath, traceLines: traceLines('l2').length, completions: completionCount('l2')};
  family.trace = {l1: traceLines('l1'), l2: traceLines('l2')};
  family.httpVersion = null;
  try {
    const version = await (await fetch(`http://127.0.0.1:${host.debugPort}/json/version`)).json();
    family.httpVersion = {browser: version.Browser ?? null};
  } catch {}
  const l2 = host;
  await killHost(l2);
  family.l2.exit = l2.exitInfo;
  family.hosts = [family.l1, family.l2];
}

let fencedError = null;
try {
  await main();
} catch (error) {
  fencedError = String(error?.stack || error);
  console.error('ERROR: ' + fencedError);
} finally {
  if (host) {
    try {
      await killHost(host);
    } catch {}
  }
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
console.error(`[p3-http] ${result.ok ? 'ok' : 'FAIL'} checks=${checks.length} failed=${failed.length}`);
if (failed.length) console.error('failed: ' + failed.map(entry => entry.name).join(', '));
console.error('result: ' + path.join(out, 'result.json'));
process.exitCode = result.ok ? 0 : 1;
