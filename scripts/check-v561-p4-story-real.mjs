// V6.1 P4 2.3/2.4 evidence: real-host storytelling skill, real text-model
// outline/paragraph attempts, vote/revoke/fallback/rollback state machine,
// crash-restart persistence and knowledge isolation.
//
// Launches the real `nai-v561-voice-workbench.exe` against an isolated data
// root seeded (only) with the default root's `workbench.text_models` setting,
// drives `v561_story_skill` and companion commands through CDP, and records
// whether the paragraph stage is closed or blocked by the configured model.
//
// When `generate-paragraph` succeeds the script also drives the full 2.3/2.4
// chain: prepare-prefetch -> play-paragraph -> narration sampling (story flag,
// positions, `v561_live_begin_audio` exclusion) -> Complete receipts auto-commit
// played history -> narration clears after the last sentence.
//
// Usage:
//   node scripts/check-v561-p4-story-real.mjs --out target-windows/tmp/v61-p4-story-real
// Options:
//   --out <dir>         evidence dir (default target-windows/tmp/v61-p4-story-real)
//   --exe <path>        desktop exe (default target-windows/build/debug/nai-v561-voice-workbench.exe)
//   --model-db <path>   sqlite holding `workbench.text_models`
//                       (default %LOCALAPPDATA%/nai-v561/nai.db)
//
// WebView2 extra args come from NAI_V561_WEBVIEW2_EXTRA_ARGS (e.g. --no-sandbox).
import {spawn, execFileSync} from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import {DatabaseSync} from 'node:sqlite';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : fallback;
};
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p4-story-real'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-v561-voice-workbench.exe'));
const dataRoot = path.join(out, 'data');
const modelDb = path.resolve(option('--model-db', path.join(process.env.LOCALAPPDATA || '', 'nai-v561', 'nai.db')));
const extraArgs = (process.env.NAI_V561_WEBVIEW2_EXTRA_ARGS || '').trim();

const TOPIC = '夜航电台：灯塔守夜人与三封旧信';
const PROMPT_A = '点题：守夜人决定在台风夜拆开第二封旧信';
const PROMPT_B = '点题：第三封信写在退潮之后';
const DEFAULT_CONFIG = {
  paragraph_min_secs: 20,
  paragraph_max_secs: 40,
  sentence_min_secs: 3,
  sentence_max_secs: 8,
  chars_per_second: 16,
};

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

function stableStringify(value) {
  if (Array.isArray(value)) return '[' + value.map(stableStringify).join(',') + ']';
  if (value && typeof value === 'object') {
    return '{' + Object.keys(value).sort()
      .map(key => JSON.stringify(key) + ':' + stableStringify(value[key]))
      .join(',') + '}';
  }
  return value === undefined ? 'null' : JSON.stringify(value);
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

async function ttsHealth() {
  try {
    const res = await fetch('http://127.0.0.1:8080/health', {signal: AbortSignal.timeout(4000)});
    const body = await res.json();
    return {ok: res.ok && body.status === 'ok' && body.backend === 'cuda', detail: body};
  } catch (error) {
    return {ok: false, error: String(error?.message || error)};
  }
}

function readSettings(dbPath) {
  const db = new DatabaseSync(dbPath, {readOnly: true});
  try {
    const rows = db.prepare('SELECT key, value_json FROM settings ORDER BY key').all();
    return Object.fromEntries(rows.map(row => [row.key, row.value_json]));
  } finally {
    db.close();
  }
}

function seedTextModels(dbPath, sourcePath) {
  if (!fs.existsSync(sourcePath)) throw new Error('model db missing: ' + sourcePath);
  const source = new DatabaseSync(sourcePath, {readOnly: true});
  let row;
  try {
    row = source.prepare("SELECT value_json, updated_at FROM settings WHERE key = 'workbench.text_models'").get();
  } finally {
    source.close();
  }
  if (!row || typeof row.value_json !== 'string') {
    throw new Error('workbench.text_models missing in ' + sourcePath);
  }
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

async function invoke(session, command, payload, timeoutMs = 20000) {
  const expression = `(async () => {
    try {
      const value = await window.__TAURI__.core.invoke(${JSON.stringify(command)}, ${JSON.stringify(payload)});
      return {ok: true, value};
    } catch (error) {
      return {ok: false, error: String(error)};
    }
  })()`;
  return await session.cdp.evaluate(expression, timeoutMs);
}

async function storyCall(session, action, payload = {}, timeoutMs = 30000) {
  const started = Date.now();
  const result = await invoke(session, 'v561_story_skill', {request: {action, ...payload}}, timeoutMs);
  return {...result, ms: Date.now() - started};
}
const inbox = async (session, name) =>
  expectOk(await invoke(session, 'v561_live_inbox', {action: 'status'}), name);
const memoryView = async (session, name) =>
  expectOk(await invoke(session, 'v561_memory', {request: {action: 'status'}}), name).view;
const faqView = async (session, name) =>
  expectOk(await invoke(session, 'v561_confirmed_faq_catalog', {request: {action: 'read'}}), name);

function branchById(view, id) {
  return (view?.branches || []).find(branch => branch.id === id) || null;
}

async function launch(tag) {
  const port = await freePort();
  const profileDir = path.join(out, `webview2-${tag}`);
  fs.rmSync(profileDir, {recursive: true, force: true});
  fs.mkdirSync(profileDir, {recursive: true});
  const stderrPath = path.join(out, `run-${tag}.stderr.log`);
  fs.writeFileSync(stderrPath, '', 'utf8');
  const child = spawn(exe, ['--data-root', dataRoot], {
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      ...process.env,
      NAI_TRACE_STORY: '1',
      NAI_TRACE_VOICE: '1',
      LOCALAPPDATA: profileDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  if (child.stderr) child.stderr.on('data', chunk => fs.appendFileSync(stderrPath, chunk));
  const target = await waitForTarget(port, t => (t.url || '').includes('v561-voice'), 30000);
  const cdp = await Cdp.connect(target.webSocketDebuggerUrl);
  await waitForShell(cdp, 30000);
  return {tag, child, cdp, port, stderrPath};
}

async function kill(session) {
  session.cdp.close();
  const exited = new Promise(resolve => session.child.once('exit', resolve));
  try {
    execFileSync('taskkill', ['/PID', String(session.child.pid), '/T', '/F'], {stdio: 'ignore'});
  } catch {}
  await Promise.race([exited, sleep(5000)]);
  await sleep(500);
}

fs.mkdirSync(out, {recursive: true});
fs.rmSync(dataRoot, {recursive: true, force: true});
fs.mkdirSync(dataRoot, {recursive: true});
if (!fs.existsSync(exe)) {
  console.error('executable missing: ' + exe);
  process.exit(1);
}

const startedAt = new Date().toISOString();
const transcript = {};
const snapshots = {};
const meta = {startedAt, exe, dataRoot, modelDb, topic: TOPIC, promptA: PROMPT_A, promptB: PROMPT_B};
let session = null;
let launcher = 0;
let blocked = null;
let settingsBeforeStory = null;
let preStoryKeys = null;
let memory0 = null;
let faq0 = null;
let lastSuccessView = null;

try {
  // ---- Isolated data root: smoke init + seed only the text model catalog ----
  const smoke = execFileSync(exe, ['--smoke', '--data-root', dataRoot], {encoding: 'utf8', timeout: 120000});
  assert('smoke initializes isolated data root', String(smoke).includes('WORKBENCH_VOICE_SMOKE_READY'), String(smoke).slice(-400));
  const seeded = seedTextModels(path.join(dataRoot, 'nai.db'), modelDb);
  transcript.seededTextModels = seeded;
  const tts = await ttsHealth();
  transcript.ttsHealth = tts;

  // ---- Launch 1: real outlines, real paragraph attempt, vote/fallback flows ----
  session = await launch(`l${++launcher}-story`);
  const models = expectOk(await invoke(session, 'v561_semantic_settings', {request: {action: 'read'}}), 'semantic settings read');
  transcript.models = models;
  assert('active text model configured', !!models?.active && !!models.models?.[models.active], models);
  const modelConfig = models.models[models.active];
  assert('text model config exposes expected knobs', typeof modelConfig.base_url === 'string' && modelConfig.base_url.startsWith('http') && typeof modelConfig.model === 'string' && modelConfig.model.length > 0 && typeof modelConfig.deadline_ms === 'number' && modelConfig.deadline_ms <= 15000, modelConfig);

  settingsBeforeStory = readSettings(path.join(dataRoot, 'nai.db'));
  preStoryKeys = Object.keys(settingsBeforeStory).sort();
  assert('isolated root starts with schema, seeded model catalog and no story state',
    preStoryKeys.includes('workbench.text_models') && !preStoryKeys.includes('workbench.story_skill')
      && !preStoryKeys.some(key => key.includes('faq') || key.includes('memory') || key.includes('seven_domain')),
    preStoryKeys);

  let story = expectOk(await storyCall(session, 'status'), 'initial story status');
  snapshots.initialStory = story;
  assert('story starts empty with generator ready and permit open',
    story.view.topic === '' && story.view.version === 0 && story.view.active_branch === null
      && story.view.branches.length === 0 && story.view.votes.length === 0 && story.view.vote_round === 0
      && story.view.vote_closes_at_ms === null && story.view.prefetch === null
      && story.view.in_flight_count === 0 && story.view.history_len === 0 && story.view.last_failure === null
      && story.generator_ready === true && story.permit_open === true,
    story);

  const inbox0 = await inbox(session, 'initial live inbox status');
  transcript.inbox0 = {voice_mode: inbox0.voice_mode, narration: inbox0.narration, voice: inbox0.voice};
  assert('live inbox starts without voice mode or narration',
    inbox0.voice_mode === false && inbox0.narration === null,
    transcript.inbox0);
  memory0 = await memoryView(session, 'initial memory status');
  faq0 = await faqView(session, 'initial faq catalog read');
  transcript.memory0 = memory0;
  transcript.faq0 = faq0;

  // Config gate: invalid ranges rejected, default range accepted.
  let res = await storyCall(session, 'set-config', {
    config: {paragraph_min_secs: 50, paragraph_max_secs: 10, sentence_min_secs: 3, sentence_max_secs: 8, chars_per_second: 16},
  });
  expectErr(res, 'invalid story config rejected', 'STORY_CONFIG_INVALID');
  res = await storyCall(session, 'set-config', {config: DEFAULT_CONFIG});
  expectOk(res, 'default story config accepted');

  // Real outline through the active text model.
  res = await storyCall(session, 'start-topic', {topic: TOPIC}, 60000);
  const start = expectOk(res, 'start-topic real outline');
  snapshots.startTopic = start;
  transcript.startTopicMs = res.ms;
  const startView = start.view;
  const outline = startView.branches[0]?.outline || [];
  assert('start-topic creates active topic branch with a real outline',
    startView.topic === TOPIC && startView.version === 1 && startView.active_branch === 'b-1-1'
      && startView.branches.length === 1
      && startView.branches[0].id === 'b-1-1' && startView.branches[0].version === 1
      && startView.branches[0].origin === 'topic' && startView.branches[0].revoked === false
      && startView.branches[0].paragraphs.length === 0
      && outline.length >= 3 && outline.length <= 8
      && outline.every(item => typeof item === 'string' && item.trim().length >= 2 && /[\u4e00-\u9fff]/.test(item))
      && new Set(outline).size === outline.length
      && startView.vote_round === 1 && startView.votes.length === 0 && startView.last_failure === null
      && start.generator_ready === true && start.permit_open === true,
    startView);

  // Real paragraph attempt. This is the stage currently blocked by the
  // reasoning-only model; the script records it and still exercises every
  // non-LLM path. If it succeeds, the full 2.3/2.4 narration chain runs.
  res = await storyCall(session, 'generate-paragraph', {}, 60000);
  transcript.generateParagraph = {ms: res.ms, ok: res.ok, error: res.ok ? null : res.error};
  if (!res.ok) {
    const code = expectErr(res, 'paragraph failure is story-coded', 'STORY_');
    assert('paragraph failure is a classified story error',
      code === 'STORY_QUOTA_EXHAUSTED' || code === 'STORY_GENERATION_FAILED', code);
    blocked = {stage: 'generate-paragraph', code, ms: res.ms, model: models.active};
    const afterFail = expectOk(await storyCall(session, 'status'), 'status after blocked paragraph').view;
    snapshots.afterBlockedParagraph = afterFail;
    assert('blocked paragraph records last_failure and leaves no paragraph or in-flight request',
      afterFail.last_failure === code && afterFail.in_flight_count === 0
        && afterFail.branches[0].paragraphs.length === 0 && afterFail.history_len === 0
        && afterFail.active_branch === 'b-1-1' && afterFail.version === 1,
      afterFail);
    expectErr(await storyCall(session, 'prepare-prefetch'),
      'prepare-prefetch without approved paragraph rejected', 'STORY_NO_PARAGRAPH');
    const emptyTake = expectOk(await storyCall(session, 'take-prefetch', {branch_id: 'b-1-1', version: 1}),
      'take-prefetch with empty slot');
    assert('take-prefetch with empty slot returns no sentences', emptyTake.sentences === null, emptyTake);
    expectErr(await storyCall(session, 'play-paragraph', {branch_id: 'b-1-1', version: 1}),
      'play-paragraph without prefetch rejected', 'STORY_STALE_BRANCH');
    expectErr(await storyCall(session, 'commit-played', {branch_id: 'b-1-1', version: 1, paragraph_index: 0, sentence_index: 0}),
      'commit-played without paragraph rejected', 'STORY_POSITION_INVALID');
    lastSuccessView = afterFail;
  } else {
    const generated = res.value;
    const sentences = generated.sentences;
    snapshots.paragraph = generated;
    assert('generate-paragraph returns a validated paragraph',
      Array.isArray(sentences) && sentences.length >= 3 && sentences.length <= 16
        && sentences.every(s => typeof s === 'string' && s.trim().length > 0)
        && generated.view.branches[0].paragraphs.length === 1
        && generated.view.branches[0].paragraphs[0].index === 0
        && generated.view.branches[0].paragraphs[0].duration_secs >= 20
        && generated.view.branches[0].paragraphs[0].duration_secs <= 40
        && generated.view.last_failure === null && generated.view.in_flight_count === 0,
      generated.view);

    assert('tts engine healthy before story playback', tts.ok, tts);
    res = await storyCall(session, 'prepare-prefetch');
    const prepared = expectOk(res, 'prepare-prefetch binds approved paragraph');
    snapshots.preparedPrefetch = prepared.view.prefetch;
    assert('prefetch binds active branch version and paragraph',
      prepared.view.prefetch?.branch_id === 'b-1-1' && prepared.view.prefetch?.version === 1
        && prepared.view.prefetch?.paragraph_index === 0
        && JSON.stringify(prepared.view.prefetch?.sentences) === JSON.stringify(sentences),
      prepared.view.prefetch);

    res = await storyCall(session, 'play-paragraph', {branch_id: 'b-1-1', version: 1}, 30000);
    const played = expectOk(res, 'play-paragraph starts story narration');
    assert('play-paragraph consumes the prefetch slot',
      played.view.prefetch === null && played.view.active_branch === 'b-1-1', played.view);

    let sawStory = false;
    let sawTotal = false;
    const positions = new Set();
    let audioConflict = null;
    let narrationFailure = null;
    let narrationEnded = false;
    let lastInbox = null;
    const deadline = Date.now() + Math.max(90000, sentences.length * 15000);
    while (Date.now() < deadline) {
      const live = await inbox(session, 'live inbox status during story playback');
      lastInbox = live;
      const narration = live.narration;
      if (!narration) {
        narrationEnded = true;
        break;
      }
      if (narration.story === true) sawStory = true;
      if (narration.total === sentences.length) sawTotal = true;
      if (typeof narration.position === 'number') positions.add(narration.position);
      if (narration.failure) {
        narrationFailure = narration.failure;
        break;
      }
      if (audioConflict === null) {
        audioConflict = await invoke(session, 'v561_live_begin_audio', {text: '主线讲稿应与故事播报互斥。'});
      }
      await sleep(250);
    }
    snapshots.playback = {
      sawStory, sawTotal, positions: [...positions].sort((a, b) => a - b),
      narrationFailure, narrationEnded,
      audioConflict, lastVoice: lastInbox?.voice ?? null,
    };
    assert('story narration runs in the single narration slot and ends without failure',
      sawStory && sawTotal && narrationEnded && narrationFailure === null && positions.size >= 1,
      snapshots.playback);
    assert('live audio narration is excluded while story narration is active',
      audioConflict && audioConflict.ok === false && String(audioConflict.error).includes('LIVE_VOICE_ACTIVE'),
      audioConflict);

    const done = expectOk(await storyCall(session, 'status'), 'status after story narration');
    snapshots.afterPlayback = done.view;
    const committed = done.view.branches.find(branch => branch.id === 'b-1-1')?.paragraphs?.[0]?.sentences?.length;
    assert('Complete receipts auto-commit one history entry per played sentence',
      done.view.history_len === sentences.length && done.view.in_flight_count === 0
        && done.view.last_failure === null && done.view.prefetch === null
        && done.view.active_branch === 'b-1-1' && committed === sentences.length,
      done.view);
    const afterInbox = await inbox(session, 'live inbox status after story narration');
    assert('narration slot freed after last sentence', afterInbox.narration === null, afterInbox.narration);
    lastSuccessView = done.view;
  }

  // ---- Prompt proposals (real outlines, inactive candidates) + vote lifecycle ----
  res = await storyCall(session, 'propose-prompt', {prompt: PROMPT_A}, 60000);
  const proposed = expectOk(res, 'propose-prompt real outline');
  snapshots.proposed = proposed;
  transcript.proposePromptMs = res.ms;
  let view = proposed.view;
  const candidateA = branchById(view, 'b-1-2');
  const voteRoundAfterStart = view.vote_round;
  assert('propose-prompt adds an inactive candidate branch without changing playback',
    view.active_branch === 'b-1-1' && view.version === 1 && view.branches.length === 2
      && candidateA && candidateA.id === 'b-1-2' && candidateA.version === 1 && candidateA.origin === 'prompt'
      && candidateA.revoked === false && candidateA.paragraphs.length === 0
      && candidateA.outline.length >= 3 && candidateA.outline.length <= 8
      && candidateA.outline.every(item => typeof item === 'string' && /[\u4e00-\u9fff]/.test(item))
      && view.vote_round === voteRoundAfterStart,
    view);

  expectErr(await storyCall(session, 'begin-vote-round', {closes_at_ms: Date.now() - 1000}),
    'past vote window rejected', 'STORY_VOTE_WINDOW_INVALID');

  let closes = Date.now() + 3500;
  res = await storyCall(session, 'begin-vote-round', {closes_at_ms: closes});
  view = expectOk(res, 'begin-vote-round opens a window').view;
  const roundA = view.vote_round;
  assert('vote round opens with future close time and cleared votes',
    view.vote_round === voteRoundAfterStart + 1 && view.vote_closes_at_ms === closes && view.votes.length === 0,
    view);

  expectErr(await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: '', branch_id: 'b-1-2'}),
    'empty uid vote rejected', 'STORY_VOTE_IDENTITY_MISSING');
  expectErr(await storyCall(session, 'cast-vote', {platform: ' ', room: 'room-1', uid: 'u-1', branch_id: 'b-1-2'}),
    'empty platform vote rejected', 'STORY_VOTE_IDENTITY_MISSING');
  expectErr(await storyCall(session, 'cast-vote', {platform: 'douyin', room: '', uid: 'u-1', branch_id: 'b-1-2'}),
    'empty room vote rejected', 'STORY_VOTE_IDENTITY_MISSING');
  expectErr(await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: 'u-2', branch_id: 'b-9-9'}),
    'unknown branch vote rejected', 'STORY_STALE_BRANCH');

  expectOk(await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: 'u-1', branch_id: 'b-1-1'}),
    'first vote for active branch');
  res = await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: 'u-1', branch_id: 'b-1-2'});
  view = expectOk(res, 'same identity changes vote to candidate').view;
  assert('same identity keeps only the last vote and no amount field is accepted',
    view.votes.length === 1 && view.votes[0].branch_id === 'b-1-2' && view.votes[0].platform === 'douyin'
      && view.votes[0].room === 'room-1' && view.votes[0].uid === 'u-1'
      && stableStringify(Object.keys(view.votes[0]).sort()) === stableStringify(['at_ms', 'branch_id', 'platform', 'room', 'uid']),
    view.votes);

  expectErr(await storyCall(session, 'resolve-vote'), 'resolve before close rejected', 'STORY_VOTE_OPEN');

  await sleep(Math.max(0, closes - Date.now()) + 350);
  expectErr(await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: 'u-3', branch_id: 'b-1-2'}),
    'late vote rejected after close', 'STORY_VOTE_CLOSED');

  res = await storyCall(session, 'resolve-vote');
  const adopted = expectOk(res, 'resolve vote adopts candidate');
  snapshots.voteAdopted = adopted;
  view = adopted.view;
  const oldBranch = branchById(view, 'b-1-1');
  const newActive = branchById(view, 'b-1-2');
  assert('vote adopts candidate, revokes previous branch and advances version',
    adopted.outcome === 'adopted:b-1-2' && view.active_branch === 'b-1-2' && view.version === 2
      && view.votes.length === 0 && view.vote_closes_at_ms === null && view.vote_round === roundA + 1
      && newActive && newActive.version === 2 && newActive.revoked === false
      && oldBranch && oldBranch.revoked === true && oldBranch.revoked_at_ms !== null && oldBranch.version === 1,
    view);

  expectErr(await storyCall(session, 'prepare-prefetch'),
    'new active branch has no approved paragraph', 'STORY_NO_PARAGRAPH');
  const staleTake = expectOk(await storyCall(session, 'take-prefetch', {branch_id: 'b-1-1', version: 1}),
    'stale take-prefetch returns empty');
  assert('stale prefetch returns no sentences', staleTake.sentences === null, staleTake);
  expectErr(await storyCall(session, 'play-paragraph', {branch_id: 'b-1-1', version: 1}),
    'stale play-paragraph rejected', 'STORY_STALE_BRANCH');
  expectErr(await storyCall(session, 'commit-played', {branch_id: 'b-1-1', version: 1, paragraph_index: 0, sentence_index: 0}),
    'stale commit-played rejected', 'STORY_STALE_BRANCH');

  // Second candidate for tie handling (id b-2-3; version stays 2).
  res = await storyCall(session, 'propose-prompt', {prompt: PROMPT_B}, 60000);
  const proposed2 = expectOk(res, 'second propose-prompt real outline');
  snapshots.proposed2 = proposed2;
  transcript.proposePrompt2Ms = res.ms;
  view = proposed2.view;
  const candidateB = branchById(view, 'b-2-3');
  assert('second candidate is added as b-2-3 under current version',
    view.branches.length === 3 && candidateB && candidateB.version === 2 && candidateB.origin === 'prompt'
      && candidateB.revoked === false && view.active_branch === 'b-1-2' && view.version === 2,
    view);

  closes = Date.now() + 1500;
  roundOf(await storyCall(session, 'begin-vote-round', {closes_at_ms: closes}), 'open tie round');
  expectOk(await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: 'u-1', branch_id: 'b-2-3'}),
    'tie vote u-1 for candidate b-2-3');
  expectOk(await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: 'u-2', branch_id: 'b-1-2'}),
    'tie vote u-2 for active b-1-2');
  await sleep(Math.max(0, closes - Date.now()) + 350);
  res = await storyCall(session, 'resolve-vote');
  const tie = expectOk(res, 'resolve tied vote');
  snapshots.tie = tie;
  view = tie.view;
  assert('tie keeps the current active branch and version',
    tie.outcome === 'kept:tie' && view.active_branch === 'b-1-2' && view.version === 2
      && view.vote_closes_at_ms === null && view.votes.length === 2,
    view);

  closes = Date.now() + 1500;
  const roundAlready = roundOf(await storyCall(session, 'begin-vote-round', {closes_at_ms: closes}), 'open already-active round');
  expectOk(await storyCall(session, 'cast-vote', {platform: 'douyin', room: 'room-1', uid: 'u-1', branch_id: 'b-1-2'}),
    'vote for already active branch');
  await sleep(Math.max(0, closes - Date.now()) + 350);
  res = await storyCall(session, 'resolve-vote');
  const already = expectOk(res, 'resolve vote for active branch');
  snapshots.alreadyActive = already;
  view = already.view;
  assert('vote for the active branch keeps it without bumping version',
    already.outcome === 'kept:already_active' && view.active_branch === 'b-1-2' && view.version === 2
      && view.vote_round === roundAlready && view.vote_closes_at_ms === null,
    view);

  closes = Date.now() + 1200;
  const roundEmpty = roundOf(await storyCall(session, 'begin-vote-round', {closes_at_ms: closes}), 'open empty round');
  await sleep(Math.max(0, closes - Date.now()) + 350);
  res = await storyCall(session, 'resolve-vote');
  const empty = expectOk(res, 'resolve empty vote round');
  snapshots.noValidVotes = empty;
  view = empty.view;
  assert('empty vote round keeps the current branch',
    empty.outcome === 'kept:no_valid_votes' && view.active_branch === 'b-1-2' && view.version === 2
      && view.votes.length === 0 && view.vote_round === roundEmpty && view.vote_closes_at_ms === null,
    view);

  // Fallback classification and rollback.
  res = await storyCall(session, 'fallback', {reason: 'STORY_QUOTA_EXHAUSTED', has_authorized_fallback: true});
  const fallback1 = expectOk(res, 'fallback with authorized content');
  snapshots.fallback1 = fallback1;
  assert('authorized fallback clears transient state and records reason',
    fallback1.outcome === 'authorized_fallback' && fallback1.view.last_failure === 'STORY_QUOTA_EXHAUSTED'
      && fallback1.view.in_flight_count === 0 && fallback1.view.prefetch === null,
    fallback1.view);

  res = await storyCall(session, 'fallback', {reason: 'STORY_GENERATION_FAILED', has_authorized_fallback: false});
  const fallback2 = expectOk(res, 'fallback without authorized content');
  snapshots.fallback2 = fallback2;
  assert('fallback without authorized content ends gracefully',
    fallback2.outcome === 'end_gracefully' && fallback2.view.last_failure === 'STORY_GENERATION_FAILED',
    fallback2.view);

  expectErr(await storyCall(session, 'fallback', {reason: 'STORY_UNCLASSIFIED', has_authorized_fallback: true}),
    'unclassified fallback reason rejected', 'STORY_FAILURE_UNCLASSIFIED');

  res = await storyCall(session, 'rollback');
  const rolled = expectOk(res, 'rollback restores previous snapshot');
  snapshots.rollback = rolled;
  assert('rollback restores the snapshot before the last commit',
    stableStringify(rolled.view) === stableStringify(fallback1.view),
    {got: rolled.view, want: fallback1.view});
  expectErr(await storyCall(session, 'rollback'), 'second rollback has no stored snapshot', 'STORY_NO_ROLLBACK');
  expectErr(await storyCall(session, 'revoke-branch', {branch_id: 'b-9-9'}), 'unknown revoke rejected', 'STORY_NOT_FOUND');

  // Isolation: story operations must not touch memory or FAQ state.
  const memory1 = await memoryView(session, 'memory status after story operations');
  const faq1 = await faqView(session, 'faq catalog after story operations');
  transcript.memory1 = memory1;
  transcript.faq1 = faq1;
  assert('story operations write neither domain memory nor FAQ catalog',
    stableStringify(memory1) === stableStringify(memory0) && stableStringify(faq1) === stableStringify(faq0),
    {memory0, memory1, faq0, faq1});

  const settingsAfterOps = readSettings(path.join(dataRoot, 'nai.db'));
  const keysAfterOps = Object.keys(settingsAfterOps).sort();
  assert('only workbench.story_skill is added to settings by story operations',
    keysAfterOps.includes('workbench.story_skill')
      && stableStringify(keysAfterOps.filter(key => key !== 'workbench.story_skill')) === stableStringify(preStoryKeys),
    {preStoryKeys, keysAfterOps});
  assert('text model catalog and other pre-existing settings are unchanged',
    preStoryKeys.every(key => settingsAfterOps[key] === settingsBeforeStory[key]),
    preStoryKeys);

  const end1 = expectOk(await storyCall(session, 'status'), 'story status before kill');
  snapshots.endLaunch1 = end1.view;
  lastSuccessView = end1.view;
  await kill(session);
  session = null;

  // At-rest inspection of the persisted story state.
  const atRest = readSettings(path.join(dataRoot, 'nai.db'));
  const storyState = JSON.parse(atRest['workbench.story_skill']);
  snapshots.sqliteStoryState = {
    schema_version: storyState.schema_version,
    revision: storyState.revision,
    has_previous: storyState.previous !== null,
    topic: storyState.topic,
    version: storyState.version,
    active_branch: storyState.active_branch,
    vote_round: storyState.vote_round,
    history_len: Array.isArray(storyState.history) ? storyState.history.length : -1,
    last_failure: storyState.last_failure,
    branches: Object.keys(storyState.branches || {}),
  };
  assert('persisted story state is versioned, bounded and holds no previous snapshot after rollback',
    storyState.schema_version === 1 && storyState.revision >= 1 && storyState.previous === null
      && storyState.topic === TOPIC && storyState.version === 2 && storyState.active_branch === 'b-1-2'
      && storyState.last_failure === 'STORY_QUOTA_EXHAUSTED'
      && storyState.branches['b-1-1'].revoked === true && storyState.branches['b-1-2'].revoked === false
      && storyState.branches['b-2-3'].revoked === false
      && Buffer.byteLength(atRest['workbench.story_skill'], 'utf8') <= 180000,
    snapshots.sqliteStoryState);
  if (blocked) {
    assert('blocked run persisted zero played history and zero paragraphs',
      storyState.history.length === 0 && storyState.branches['b-1-1'].paragraphs.length === 0
        && storyState.branches['b-1-2'].paragraphs.length === 0,
      {history: storyState.history.length, paragraphs: storyState.branches['b-1-1'].paragraphs.length});
  } else {
    const history = storyState.history;
    assert('successful run persisted one ordered history entry per played sentence',
      history.length === (lastSuccessView?.history_len ?? -1) && history.length > 0
        && history.every((record, index) =>
          record.branch_id === 'b-1-1' && record.version === 1 && record.paragraph_index === 0
            && record.sentence_index === index && typeof record.played_at_ms === 'number')
        && !('source' in history[0]) && !('content' in history[0]),
      history);
  }
  assert('no FAQ or domain-memory settings exist at rest',
    !Object.keys(atRest).some(key => key.includes('faq') || key.includes('seven_domain') || key.includes('memory')),
    Object.keys(atRest).sort());

  const stderr1 = fs.readFileSync(path.join(out, 'run-l1-story.stderr.log'), 'utf8');
  const storyLlmLines = stderr1.split(/\r?\n/).filter(line => line.startsWith('STORY_LLM '));
  transcript.storyLlmLines = storyLlmLines;
  if (blocked) {
    assert('debug trace records the truncated model call behind the paragraph block',
      storyLlmLines.some(line => line.includes('max_tokens=1024') && line.includes('error=RESPONSE_TRUNCATED')),
      storyLlmLines);
  }

  // ---- Launch 2: persisted state survives restart; revocation and closed gates ----
  session = await launch(`l${++launcher}-after-restart`);
  const restarted = expectOk(await storyCall(session, 'status'), 'story status after restart');
  snapshots.afterRestart = restarted;
  assert('story state persists across real process restart and still opens',
    stableStringify(restarted.view) === stableStringify(lastSuccessView)
      && restarted.generator_ready === true && restarted.permit_open === true,
    {restarted: restarted.view, expected: lastSuccessView});
  const modelsAfter = expectOk(await invoke(session, 'v561_semantic_settings', {request: {action: 'read'}}), 'semantic settings after restart');
  assert('text model catalog persists across restart', stableStringify(modelsAfter) === stableStringify(models), modelsAfter);
  const memory2 = await memoryView(session, 'memory status after restart');
  const faq2 = await faqView(session, 'faq catalog after restart');
  assert('memory and FAQ stay unchanged after restart',
    stableStringify(memory2) === stableStringify(memory0) && stableStringify(faq2) === stableStringify(faq0),
    {memory2, faq2});
  expectErr(await storyCall(session, 'rollback'), 'consumed rollback snapshot stays consumed after restart', 'STORY_NO_ROLLBACK');
  expectErr(await storyCall(session, 'play-paragraph', {branch_id: 'b-1-1', version: 1}),
    'stale branch still rejected after restart', 'STORY_STALE_BRANCH');

  res = await storyCall(session, 'revoke-active');
  const revoked = expectOk(res, 'revoke-active closes the active branch');
  snapshots.revokedActive = revoked;
  view = revoked.view;
  const voteRoundBeforeRevoke = snapshots.afterRestart.view.vote_round;
  assert('revoke-active clears playback branch, revokes all branches and advances version',
    view.active_branch === null && view.version === 3 && view.vote_closes_at_ms === null
      && view.votes.length === 0 && view.prefetch === null && view.in_flight_count === 0
      && view.vote_round === voteRoundBeforeRevoke + 1
      && view.branches.length === 3 && view.branches.every(branch => branch.revoked === true && branch.revoked_at_ms !== null),
    view);
  expectErr(await storyCall(session, 'revoke-active'), 'revoke-active without active branch rejected', 'STORY_NOT_STARTED');
  expectErr(await storyCall(session, 'generate-paragraph'), 'generate-paragraph without active branch rejected', 'STORY_NOT_STARTED');
  expectErr(await storyCall(session, 'propose-prompt', {prompt: PROMPT_A}), 'propose-prompt without active branch rejected', 'STORY_NOT_STARTED');
  const takeAfter = expectOk(await storyCall(session, 'take-prefetch', {branch_id: 'b-1-2', version: 2}),
    'take-prefetch after revoke returns empty');
  assert('take-prefetch after revoke returns no sentences', takeAfter.sentences === null, takeAfter);
  expectErr(await storyCall(session, 'commit-played', {branch_id: 'b-1-2', version: 2, paragraph_index: 0, sentence_index: 0}),
    'commit-played without active branch rejected', 'STORY_NOT_STARTED');
  snapshots.endLaunch2 = expectOk(await storyCall(session, 'status'), 'story status at end of launch 2').view;
  assert('history survives revocation', snapshots.endLaunch2.history_len === lastSuccessView.history_len, snapshots.endLaunch2);

  const memory3 = await memoryView(session, 'memory status after revoke');
  const faq3 = await faqView(session, 'faq catalog after revoke');
  assert('revocation writes neither domain memory nor FAQ catalog',
    stableStringify(memory3) === stableStringify(memory0) && stableStringify(faq3) === stableStringify(faq0),
    {memory3, faq3});
  await kill(session);
  session = null;

  // ---- Launch 3: state with no active branch and revoked history still opens ----
  session = await launch(`l${++launcher}-revoked-restart`);
  const finalStory = expectOk(await storyCall(session, 'status'), 'story status after revoked restart');
  snapshots.finalStory = finalStory.view;
  assert('revoked state persists across restart and opens cleanly',
    stableStringify(finalStory.view) === stableStringify(snapshots.endLaunch2)
      && finalStory.generator_ready === true && finalStory.permit_open === true,
    {final: finalStory.view, expected: snapshots.endLaunch2});
  await kill(session);
  session = null;

  const finalSettings = readSettings(path.join(dataRoot, 'nai.db'));
  assert('settings still hold only story skill added by the run',
    stableStringify(Object.keys(finalSettings).sort())
      === stableStringify([...preStoryKeys, 'workbench.story_skill'].sort()),
    Object.keys(finalSettings).sort());

  const result = {
    ...meta,
    finishedAt: new Date().toISOString(),
    ok: true,
    blocked,
    modelConfig,
    checks,
    snapshots,
    transcript,
  };
  fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
  const status = blocked ? `; paragraph stage blocked: ${blocked.code}` : '';
  console.log(`[p4] ok ${checks.length} checks${status}`);
  console.log('result: ' + path.join(out, 'result.json'));
} catch (error) {
  const result = {
    ...meta,
    finishedAt: new Date().toISOString(),
    ok: false,
    blocked,
    error: String(error?.message || error),
    checks,
    snapshots,
    transcript,
  };
  fs.writeFileSync(path.join(out, 'result.json'), JSON.stringify(result, null, 2), 'utf8');
  console.error('[p4] FAIL ' + result.error);
  console.error(`checks passed: ${checks.filter(c => c.ok).length}, failed: ${checks.filter(c => !c.ok).length}`);
  console.error('result: ' + path.join(out, 'result.json'));
  if (session) await kill(session);
  process.exitCode = 1;
}

function roundOf(res, name) {
  return expectOk(res, name).view.vote_round;
}
