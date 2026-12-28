// V6.1 P8 3.1 baseline evidence: 10-minute real local-voice baseline on the
// real desktop host, recording build, environment, latency percentiles, queue
// peaks, memory, VRAM, A/V drift (not measured without avatar), cost and
// failures.
//
// Starts the real `nai-v561-voice-workbench.exe` against an isolated data root
// (so the host creates its default pure-voice audiocpp session profile), writes
// a fixed authorized text library, authorizes it via the host command, starts
// `v561_live_begin_library`, then samples `v561_live_inbox status` and
// `v561_narrative_library list` until the requested duration elapses while
// sampling process memory (`tasklist`) and GPU VRAM/util/temp/power
// (`nvidia-smi`) on a slower cadence. Finally stops playback and writes
// <out>/baseline.json (build + environment + metrics + assessment),
// <out>/samples.jsonl, <out>/sys.jsonl and <out>/exe.stderr.log.
//
// Usage:
//   node scripts/check-v561-p8-baseline.mjs --seconds 600 --out target-windows/tmp/v61-p8-baseline
// Options:
//   --seconds <n>     requested continuous playback seconds (default 600)
//   --sample-ms <n>   inbox/catalog poll interval in ms (default 1000)
//   --sys-ms <n>      memory/GPU sampling interval in ms (default 5000)
//   --out <dir>       evidence dir (default target-windows/tmp/v61-p8-baseline)
//   --exe <path>      desktop exe (default target-windows/build/debug/nai-v561-voice-workbench.exe)
//   --library <dir>   reuse an existing authorized directory instead of writing fixed texts
//   --data-root <dir> reuse an existing data root (default <out>/data)
//   --keep-going      do not exit early on a hard failure
//   --analyze         re-run the assessment over existing samples.jsonl,
//                     sys.jsonl, exe.stderr.log and baseline.json without
//                     starting the workbench
//
// WebView2 extra args come from NAI_V561_WEBVIEW2_EXTRA_ARGS (e.g. --no-sandbox).
import {spawn, execFile, execFileSync} from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import {promisify} from 'node:util';

const execFileP = promisify(execFile);

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : fallback;
};
const seconds = Number(option('--seconds', '600'));
const sampleMs = Number(option('--sample-ms', '1000'));
const sysMs = Number(option('--sys-ms', '5000'));
const out = path.resolve(option('--out', 'target-windows/tmp/v61-p8-baseline'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-v561-voice-workbench.exe'));
const libraryArg = option('--library', null);
const dataRootArg = option('--data-root', null);
const keepGoing = args.includes('--keep-going');
if (!Number.isFinite(seconds) || seconds < 30 || seconds > 3600) {
  console.error('--seconds must be in [30, 3600]');
  process.exit(2);
}
if (!Number.isFinite(sampleMs) || sampleMs < 200 || sampleMs > 10000) {
  console.error('--sample-ms must be in [200, 10000]');
  process.exit(2);
}
if (!Number.isFinite(sysMs) || sysMs < 1000 || sysMs > 60000) {
  console.error('--sys-ms must be in [1000, 60000]');
  process.exit(2);
}

const sleep = (ms) => new Promise(resolve => setTimeout(resolve, ms));
const now = () => Date.now();
// The host's pure-voice profile plays 24 kHz samples (`v561-clock-bridge`).
const SAMPLE_RATE = 24000;

// Re-assess a finished evidence directory without touching the raw samples.
if (args.includes('--analyze')) {
  const metaPath = path.join(out, 'baseline.json');
  const samplesPath = path.join(out, 'samples.jsonl');
  const sysPath = path.join(out, 'sys.jsonl');
  const stderrPath = path.join(out, 'exe.stderr.log');
  if (!fs.existsSync(metaPath) || !fs.existsSync(samplesPath)) {
    console.error('--analyze needs existing baseline.json and samples.jsonl in ' + out);
    process.exit(2);
  }
  const previous = JSON.parse(fs.readFileSync(metaPath, 'utf8'));
  const {assessment: _discarded, ...meta} = previous;
  const samples = buildSamples(fs.readFileSync(samplesPath, 'utf8').trim().split('\n').filter(Boolean));
  const sysSamples = fs.existsSync(sysPath)
    ? buildSamples(fs.readFileSync(sysPath, 'utf8').trim().split('\n').filter(Boolean))
    : [];
  const stderrText = fs.existsSync(stderrPath) ? fs.readFileSync(stderrPath, 'utf8') : '';
  const analysis = assessBaseline(samples, sysSamples, meta, stderrText);
  const backup = path.join(out, 'baseline.before-analyze.json');
  if (!fs.existsSync(backup)) {
    fs.writeFileSync(backup, JSON.stringify(previous, null, 2), 'utf8');
  }
  fs.writeFileSync(metaPath, JSON.stringify({...meta, assessment: analysis}, null, 2), 'utf8');
  const line = `[p8-baseline] ${analysis.ok ? 'ok' : 'FAIL'} ${JSON.stringify(summaryLine(analysis))}`;
  fs.writeSync(1, line + '\nresult: ' + metaPath + '\n');
  process.exit(analysis.ok ? 0 : 1);
}

// Four fixed Chinese prose files (20 sentences each). Sentences are short so
// the host's sentence splitter yields one playback unit per line; four files
// make one complete sequential round, then `rotate` starts the next round.
const LIBRARY_TEXTS = {
  '01-night-harbor.txt': [
    '夜航工作台在晚上八点准时开始今天的节目。',
    '港口的风从东边吹来，带着一点潮湿的盐味。',
    '远处的灯塔每隔十二秒转动一次光束。',
    '值班员把今晚的节目单贴在操作台旁边。',
    '第一段讲述从一艘旧船的名字开始。',
    '那艘船在二十年前跑过很远的北方航线。',
    '船长喜欢在甲板上记录天气和潮汐。',
    '他写下的本子后来被船员们轮流保存。',
    '每一次出发之前，大家都会检查缆绳和灯光。',
    '海面安静下来时，发动机的声音格外清楚。',
    '灯塔守夜人会在午夜前巡一遍楼梯。',
    '他习惯把每一班的温度写进值班日志。',
    '清晨的雾散开以后，港口重新变得忙碌。',
    '小船陆续离岸，水面留下细细的波纹。',
    '今天的节目到这里告一段落，我们稍后继续。',
    '故事里的人总会在下一段再次出现。',
    '声音沿着夜色传得很远，又轻轻停在窗边。',
    '请把注意力交给下一段新的讲述。',
    '灯光从左侧移到右侧，舞台准备换景。',
    '本段结束，我们继续听下一位讲述者。',
  ].join('\n'),
  '02-lighthouse-tide.txt': [
    '潮汐表上写着今天傍晚会有一轮较高的水位。',
    '灯塔下面的石阶被海水打湿了一大半。',
    '守夜人把信号灯擦干净，又检查了备用电池。',
    '他记得每一艘经过这里的船大概什么时候回来。',
    '潮水上涨时，礁石只剩下最上面的几个尖角。',
    '海鸟站在木桩上等待退潮后的浅滩。',
    '有一封旧信一直放在值班室的抽屉里。',
    '信上写着关于一场大雾和一次平安返航。',
    '信纸的边缘已经发黄，字迹仍然清楚。',
    '每天晚上他都把灯塔的旋转次数记下来。',
    '遇到风大的日子，玻璃外会传来持续的低响。',
    '后来新的自动设备接替了大部分工作。',
    '守夜人仍然保留着亲手检查灯光的习惯。',
    '他说机器可以提醒时间，但人要看一眼海面。',
    '这段潮汐的故事先讲到这里，接下来换一个场景。',
    '海面恢复了平静，灯影落在水面上。',
    '远方的港口开始亮起零星的灯火。',
    '夜风从窗缝里进来，带着一点凉意。',
    '让我们把频道留给下一段内容。',
    '下一段马上开始，请继续收听。',
  ].join('\n'),
  '03-migrating-birds.txt': [
    '每年秋末，成群的候鸟会沿着海岸线向南飞行。',
    '它们通常在清晨出发，借助稳定的气流节省力气。',
    '领头的鸟保持固定队形，后面的鸟依次跟上。',
    '浅滩和水塘是它们途中最重要的休息点。',
    '观察员在木屋里记录每天经过的鸟群数量。',
    '风太大的时候，整个队伍会停下来等一等。',
    '候鸟对方向非常敏感，阴天也能找到路线。',
    '湿地里的芦苇为它们提供了隐蔽的落脚处。',
    '天气转冷以后，昆虫变少，它们必须继续南迁。',
    '有些鸟会在同一个湖泊停留很多年。',
    '观察日志里标出了每一次明显的变化。',
    '附近的村民在收获季节会特意留出一片水田。',
    '这样鸟群就有地方喝水，也能安全过夜。',
    '太阳落山前，天空中的队列渐渐变稀。',
    '本段关于候鸟的记录到此结束。',
    '下一段将讲述另一种季风里的日常。',
    '夜色降临，风从远处的水面吹过来。',
    '声音在安静的空气里显得很清晰。',
    '请继续跟随接下来的讲述。',
    '我们马上进入下一段内容。',
  ].join('\n'),
  '04-valley-radio.txt': [
    '山谷里有一间小屋子，里面放着一台旧收音机。',
    '每天傍晚，附近的住户会打开它听天气预报。',
    '收音机的旋钮有些松动，需要轻轻转一下。',
    '天线从屋顶伸出去，指向东边的山脊。',
    '有时候信号不好，广播里只剩下细细的杂音。',
    '老人会调整位置，直到声音重新变得清楚。',
    '他记得很多年前第一次听到远程广播的晚上。',
    '那时整条山谷只有这一台收音机。',
    '邻居们会搬着小板凳坐在门口一起听。',
    '广播里有音乐，也有远方的新闻和故事。',
    '后来电线架进了山里，收音机仍然开着。',
    '老人说，听广播能让夜晚显得不那么长。',
    '每到整点，电台会播一段固定的提示音。',
    '孩子们最喜欢的是晚间的一档讲故事节目。',
    '这一段山谷的电波故事暂时讲到这里。',
    '下一段会带着新的内容回到节目中来。',
    '窗外的风停了，树影落在桌面上。',
    '收音机的指示灯在暗处发出微弱的亮光。',
    '我们稍作停顿，然后继续播放。',
    '新的一段内容即将开始。',
  ].join('\n'),
};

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
  const deadline = now() + timeoutMs;
  let lastError = '';
  while (now() < deadline) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      const targets = await response.json();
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

async function ttsHealth() {
  try {
    const res = await fetch('http://127.0.0.1:8080/health', {signal: AbortSignal.timeout(4000)});
    const body = await res.json();
    return {ok: res.ok && body.status === 'ok' && body.backend === 'cuda', detail: body};
  } catch (error) {
    return {ok: false, error: String(error?.message || error)};
  }
}

function sentenceCounts(dir) {
  const files = fs.readdirSync(dir).filter(name => /\.(txt|md)$/i.test(name)).sort();
  const sha256 = crypto.createHash('sha256');
  let sentences = 0;
  for (const name of files) {
    const text = fs.readFileSync(path.join(dir, name), 'utf8');
    sha256.update(name).update('\0').update(text).update('\0');
    sentences += text.split(/[。！？；\n]+/).map(s => s.trim()).filter(Boolean).length;
  }
  return {files: files.length, sentences, directory_sha256: sha256.digest('hex')};
}

function buildSamples(lines) {
  return lines.map(line => JSON.parse(line));
}

// Deterministic analysis over the sampled host state. Kept export-free so the
// script stays a single self-contained acceptance runner.
function assess(samples, meta) {
  const problems = [];
  if (samples.length < 2) problems.push('fewer than two samples');
  const first = samples[0];
  const last = samples[samples.length - 1];
  if (meta.elapsedMs < meta.requestedSeconds * 1000) problems.push(`elapsed ${meta.elapsedMs}ms < requested ${meta.requestedSeconds}s`);
  if (meta.startError) problems.push('start error: ' + meta.startError);

  let historyDelta = 0;
  let failures = [];
  let absent = 0;
  let unauthorizedSamples = 0;
  let storyTurns = 0;
  let maxHistoryStep = 0;
  let prevHistory = meta.startHistory ?? first.cat.history;
  let deviceCompletedSamples = 0;
  let lastPlayedValues = new Set();
  let nonZeroSamples = 0;

  // Per-round selection order and per-content sentence index progression.
  const roundOrder = new Map();
  const contentSeen = new Set();
  const sentenceProgress = [];
  const cursorMismatches = [];
  let duplicateInRound = 0;
  let backwardSentence = 0;
  let positionBackward = 0;
  let positionMax = 0;

  for (const s of samples) {
    const inbox = s.inbox;
    const cat = s.cat;
    const narration = inbox.narration;
    const references = Array.isArray(cat.references) ? cat.references : [];
    if (!references.length || references.some(reference => reference.status !== null)) {
      unauthorizedSamples++;
    }
    if (!narration) {
      absent++;
      continue;
    }
    if (narration.failure) failures.push({t: s.t, failure: narration.failure});
    if (narration.story) storyTurns++;
    const pos = narration.position ?? null;
    if (pos !== null) positionMax = Math.max(positionMax, pos);
    if (inbox.voice && inbox.voice.completed) deviceCompletedSamples++;
    if (typeof inbox.last_played_sample === 'number') {
      lastPlayedValues.add(inbox.last_played_sample);
      if (inbox.last_played_sample > 0) nonZeroSamples++;
    }
    if (cat.history > prevHistory) {
      const step = cat.history - prevHistory;
      maxHistoryStep = Math.max(maxHistoryStep, step);
      historyDelta += step;
      prevHistory = cat.history;
    }
    const program = narration.program;
    if (program) {
      const roundKey = program.round;
      if (!roundOrder.has(roundKey)) roundOrder.set(roundKey, []);
      const order = roundOrder.get(roundKey);
      if (order[order.length - 1] !== program.content_id) {
        if (order.includes(program.content_id)) duplicateInRound++;
        order.push(program.content_id);
      }
    }
    const cp = cat.checkpoint;
    if (cp) {
      const key = `${cp.round}:${cp.content_id}`;
      if (!contentSeen.has(key)) {
        contentSeen.add(key);
        sentenceProgress.push({key, lastIndex: cp.sentence_index});
      } else {
        const row = sentenceProgress[sentenceProgress.length - 1];
        if (row.key === key && cp.sentence_index < row.lastIndex && !cp.pending) backwardSentence++;
        if (row.key === key) row.lastIndex = Math.max(row.lastIndex, cp.sentence_index);
      }
      if (program && program.content_id !== cp.content_id) {
        if (cursorMismatches.length < 20) cursorMismatches.push({t: s.t, program: program.content_id, checkpoint: cp.content_id, pending: cp.pending});
      }
    }
  }
  if (absent > 0) problems.push(`narration absent in ${absent} samples`);
  if (unauthorizedSamples > 0) problems.push(`authorized reference missing or rejected in ${unauthorizedSamples} samples`);
  if (failures.length) problems.push(`narration failure: ${failures[0].failure}`);
  if (storyTurns > 0) problems.push(`story narration seen in ${storyTurns} samples`);
  if (maxHistoryStep > 1) problems.push(`history advanced by ${maxHistoryStep} in one sample`);
  if (duplicateInRound > 0) problems.push(`duplicate content in one sequential round: ${duplicateInRound}`);
  if (backwardSentence > 0) problems.push(`sentence index went backward: ${backwardSentence}`);
  if (deviceCompletedSamples === 0) problems.push('no completed device receipt observed in samples');
  if (nonZeroSamples === 0) problems.push('no non-zero last_played_sample observed');

  const orders = [...roundOrder.entries()].sort((a, b) => a[0] - b[0]).map(([round, ids]) => ({round, ids}));
  // A 30 minute run can end inside a round, so a later round only needs to be
  // a prefix of the first round's sequential order.
  const canonical = orders[0]?.ids ?? [];
  for (const order of orders.slice(1)) {
    const prefix = canonical.slice(0, order.ids.length);
    if (order.ids.length > canonical.length || order.ids.some((id, i) => id !== prefix[i])) {
      problems.push(`round order differs between rounds: ${orders.map(o => `${o.round}:${o.ids.length}`).join('/')}`);
      break;
    }
  }

  return {
    ok: problems.length === 0,
    problems,
    samples: samples.length,
    elapsed_ms: meta.elapsedMs,
    history_delta: historyDelta,
    final_history: last.cat.history,
    final_round: last.cat.round,
    final_used_in_round: last.cat.used_in_round,
    final_remaining_in_round: last.cat.remaining_in_round,
    entries: last.cat.entries,
    rounds_observed: orders.length,
    round_order: orders,
    distinct_contents: [...new Set(orders.flatMap(o => o.ids))].length,
    max_history_step: maxHistoryStep,
    device_completed_samples: deviceCompletedSamples,
    last_played_sample_values: [...lastPlayedValues].sort((a, b) => a - b),
    non_zero_last_played_samples: nonZeroSamples,
    max_narration_position: positionMax,
    cursor_mismatch_samples: cursorMismatches.length,
    narration_absent_samples: absent,
    story_samples: storyTurns,
    final_checkpoint: last.cat.checkpoint,
    final_narration: last.inbox.narration ?? null,
  };
}

function percentile(sorted, p) {
  if (!sorted.length) return null;
  const i = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return Math.round(sorted[i] * 10) / 10;
}

function stats(values) {
  const clean = values.filter(v => Number.isFinite(v));
  if (!clean.length) return {count: 0, p50: null, p95: null, p99: null, min: null, max: null};
  const sorted = [...clean].sort((a, b) => a - b);
  return {
    count: sorted.length,
    p50: percentile(sorted, 50),
    p95: percentile(sorted, 95),
    p99: percentile(sorted, 99),
    min: Math.round(sorted[0] * 10) / 10,
    max: Math.round(sorted[sorted.length - 1] * 10) / 10,
  };
}

// Parses the debug-only `voice-check` trace lines written by the host when
// NAI_TRACE_VOICE=1. Only complete settled sentences are used for latency.
function parseVoiceTrace(text) {
  const settles = [];
  const stages = [];
  const other = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trimEnd();
    if (!line) continue;
    const m = /^voice-check (\d+) event=(\d+) settle busy=false completed=(true|false) code=(\S+) kind=(\d+) samples=Some\((\d+)\) played=Some\((\d+)\) state=(\w+) settled=(\w+)$/.exec(line);
    if (m) {
      settles.push({
        t: Number(m[1]), event: Number(m[2]), completed: m[3] === 'true', code: m[4],
        kind: Number(m[5]), samples: Number(m[6]), played: Number(m[7]), state: m[8], settled: m[9],
      });
      continue;
    }
    if (/^voice-check \d+ event=\d+ (completed=|stages=|chat=)/.test(line)) {
      stages.push(line);
      continue;
    }
    other.push(line);
  }
  return {settles, stages, other};
}

function latencyReport(trace, meta) {
  const settles = trace.settles;
  const complete = settles.filter(e => e.completed && e.code === 'COMPLETED'
    && e.state === 'Complete' && e.settled === 'Complete' && e.played === e.samples && e.samples > 0);
  const audioMs = complete.map(e => (e.samples * 1000) / SAMPLE_RATE);
  const intervals = [];
  const gaps = [];
  for (let i = 1; i < complete.length; i++) {
    const delta = complete[i].t - complete[i - 1].t;
    intervals.push(delta);
    // Estimate the silence between two consecutive settled sentences: the
    // elapsed time between completions minus the next sentence's audio.
    gaps.push(delta - audioMs[i]);
  }
  const firstCompleteMs = complete.length && Number.isFinite(meta.beginAt) ? complete[0].t - meta.beginAt : null;
  return {
    settle_events: settles.length,
    complete_events: complete.length,
    incomplete_settle_events: settles.length - complete.length,
    stages_lines: trace.stages.length,
    unexpected_stderr_lines: trace.other.length,
    unexpected_stderr_sample: trace.other.slice(0, 10),
    total_audio_ms: Math.round(audioMs.reduce((a, b) => a + b, 0)),
    first_complete_ms: firstCompleteMs,
    first_sound_est_ms: firstCompleteMs !== null && audioMs.length ? Math.round(firstCompleteMs - audioMs[0]) : null,
    audio_ms: stats(audioMs),
    sentence_cycle_ms: stats(intervals),
    gap_est_ms: stats(gaps),
    negative_gap_samples: gaps.filter(g => g < 0).length,
  };
}

function memoryReport(sysSamples, meta) {
  const rows = sysSamples.map(s => {
    const procs = Array.isArray(s.procs) ? s.procs : [];
    const sum = list => Math.round((list.reduce((a, p) => a + (p.mem_kb || 0), 0) / 1024) * 10) / 10;
    return {
      t: s.t,
      nai_mb: sum(procs.filter(p => /^nai[-_]/i.test(p.name))),
      nai_procs: procs.filter(p => /^nai[-_]/i.test(p.name)).length,
      webview2_mb: sum(procs.filter(p => p.name.toLowerCase() === 'msedgewebview2.exe')),
      wsl_mb: sum(procs.filter(p => /^(vmmem|wsl)/i.test(p.name))),
      free_mb: s.free_mb,
      gpu: s.gpu ?? null,
    };
  });
  const series = (key) => {
    const values = rows.map(r => r[key]).filter(v => Number.isFinite(v));
    if (!values.length) return null;
    let peak = rows[0];
    for (const r of rows) if ((r[key] ?? -Infinity) > (peak[key] ?? -Infinity)) peak = r;
    return {
      start: Math.round(rows[0][key] * 10) / 10,
      min: Math.round(Math.min(...values) * 10) / 10,
      max: Math.round(Math.max(...values) * 10) / 10,
      end: Math.round(rows[rows.length - 1][key] * 10) / 10,
      peak_at_ms: Number.isFinite(meta.beginAt) ? peak.t - meta.beginAt : null,
    };
  };
  const gpuValues = (key) => rows.map(r => (r.gpu && Number.isFinite(r.gpu[key]) ? r.gpu[key] : null)).filter(v => v !== null);
  const gpuSeries = (key) => {
    const values = gpuValues(key);
    if (!values.length) return null;
    return {start: values[0], min: Math.min(...values), max: Math.max(...values), end: values[values.length - 1]};
  };
  const free = rows.map(r => r.free_mb).filter(Number.isFinite);
  return {
    samples: rows.length,
    first_at_ms: rows.length && Number.isFinite(meta.beginAt) ? rows[0].t - meta.beginAt : null,
    last_at_ms: rows.length && Number.isFinite(meta.beginAt) ? rows[rows.length - 1].t - meta.beginAt : null,
    nai_mb: series('nai_mb'),
    webview2_mb: series('webview2_mb'),
    wsl_mb: series('wsl_mb'),
    free_mb_min: free.length ? Math.min(...free) : null,
    gpu_used_mb: gpuSeries('used_mb'),
    gpu_util_max: gpuSeries('util')?.max ?? null,
    gpu_temp_c_max: gpuSeries('temp_c')?.max ?? null,
    gpu_power_w_max: gpuSeries('power_w')?.max ?? null,
    gpu_idle: meta.idleSys && meta.idleSys.gpu ? meta.idleSys.gpu : null,
  };
}

function assessBaseline(samples, sysSamples, meta, stderrText) {
  const base = assess(samples, meta);
  const trace = parseVoiceTrace(stderrText);
  const latency = latencyReport(trace, meta);
  const memory = memoryReport(sysSamples, meta);
  const problems = [...base.problems];
  const streamDiag = (stderrText.match(/NAI_STREAM_[A-Z_]+/g) || []).length;
  const panics = (stderrText.match(/panicked at/g) || []).length;
  if (latency.settle_events === 0) problems.push('no settle events in trace');
  if (latency.incomplete_settle_events > 0) problems.push(`incomplete settle events: ${latency.incomplete_settle_events}`);
  if (latency.unexpected_stderr_lines > 0) problems.push(`unexpected stderr lines: ${latency.unexpected_stderr_lines}`);
  if (streamDiag > 0) problems.push(`NAI_STREAM diagnostics: ${streamDiag}`);
  if (panics > 0) problems.push(`panic in stderr: ${panics}`);
  if (sysSamples.length < 2) {
    problems.push('fewer than two sys samples');
  } else {
    const expected = Math.floor((base.elapsed_ms || 0) / sysMs);
    if (sysSamples.length < Math.floor(expected * 0.7)) problems.push(`sys samples ${sysSamples.length} < 70% of ${expected}`);
    if (!(memory.gpu_used_mb && memory.gpu_used_mb.max > 0)) problems.push('no GPU VRAM sample observed');
    if (!(memory.nai_mb && memory.nai_mb.max > 0)) problems.push('no host process memory sample observed');
  }
  if (meta.stop) {
    if (meta.stop.inbox && meta.stop.inbox.narration !== null) problems.push('narration still active after stop');
    if (meta.stop.after && meta.stop.after.narration !== null) problems.push('narration revived after stop');
  }

  let queuedReviewsMax = 0;
  let commentsMax = 0;
  let reviewQueueFullSamples = 0;
  let avatarAutoSamples = 0;
  const codes = {};
  for (const s of samples) {
    const inbox = s.inbox || {};
    if (Number.isFinite(inbox.queued_reviews)) queuedReviewsMax = Math.max(queuedReviewsMax, inbox.queued_reviews);
    if (Array.isArray(inbox.comments)) commentsMax = Math.max(commentsMax, inbox.comments.length);
    if (inbox.review_queue_full === true) reviewQueueFullSamples++;
    if (inbox.avatar_auto === true) avatarAutoSamples++;
    const code = inbox.voice && inbox.voice.code;
    if (code) codes[code] = (codes[code] || 0) + 1;
  }
  return {
    ...base,
    ok: problems.length === 0,
    problems,
    latency,
    memory,
    queue_peak: {
      queued_reviews: queuedReviewsMax,
      comments: commentsMax,
      review_queue_full_samples: reviewQueueFullSamples,
      narration_position_max: base.max_narration_position,
    },
    voice_codes: codes,
    avatar_auto_samples: avatarAutoSamples,
    stderr: {
      NAI_STREAM_diagnostics: streamDiag,
      panics,
      settle_lines: latency.settle_events,
      other_lines: latency.unexpected_stderr_lines,
    },
    cost: {
      currency: 'CNY',
      llm_calls: 0,
      llm_cost: 0,
      note: '纯本地授权文本库讲述，无云端 LLM/付费调用；TTS 为本机 audiocpp CosyVoice3',
    },
    av_drift: {
      measured: false,
      value_ms: null,
      reason: '未启动数字人视频管线（ACC-V561-HEAD-01 受 SETUP-01 内存缺口未测），本轮为纯语音基线',
    },
  };
}

function summaryLine(a) {
  return {
    elapsed_ms: a.elapsed_ms,
    samples: a.samples,
    sys_samples: a.memory.samples,
    history_delta: a.history_delta,
    device_completed_samples: a.device_completed_samples,
    settle_events: a.latency.settle_events,
    first_sound_est_ms: a.latency.first_sound_est_ms,
    gap_p50_ms: a.latency.gap_est_ms.p50,
    gap_p95_ms: a.latency.gap_est_ms.p95,
    gap_p99_ms: a.latency.gap_est_ms.p99,
    host_mem_peak_mb: a.memory.nai_mb ? a.memory.nai_mb.max : null,
    webview2_mem_peak_mb: a.memory.webview2_mb ? a.memory.webview2_mb.max : null,
    vram_peak_mb: a.memory.gpu_used_mb ? a.memory.gpu_used_mb.max : null,
    problems: a.problems,
  };
}

function fileInfo(target) {
  const stat = fs.statSync(target);
  const hash = crypto.createHash('sha256');
  const fd = fs.openSync(target, 'r');
  const buffer = Buffer.alloc(1 << 20);
  try {
    let read;
    while ((read = fs.readSync(fd, buffer, 0, buffer.length, null)) > 0) hash.update(buffer.subarray(0, read));
  } finally {
    fs.closeSync(fd);
  }
  return {path: target, bytes: stat.size, mtime: stat.mtimeMs, sha256: hash.digest('hex')};
}

function gitBuildInfo() {
  const info = {};
  try {
    info.gitHead = execFileSync('git', ['rev-parse', 'HEAD'], {encoding: 'utf8', timeout: 8000}).trim();
    const porcelain = execFileSync('git', ['status', '--porcelain'], {encoding: 'utf8', timeout: 8000}).trim();
    info.gitDirty = porcelain.length > 0;
    info.dirtyFiles = porcelain ? porcelain.split(/\r?\n/).length : 0;
  } catch (error) {
    info.gitError = String(error?.message || error);
  }
  try {
    info.rustc = execFileSync('rustc', ['--version'], {encoding: 'utf8', timeout: 8000}).trim();
  } catch {}
  return info;
}

function runPowerShell(script) {
  return execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
    '[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; ' + script], {
    encoding: 'utf8', timeout: 10000, windowsHide: true,
  });
}

function collectEnvironment() {
  const env = {
    platform: process.platform,
    osRelease: os.release(),
    cpu: os.cpus()[0]?.model ?? null,
    cpuLogical: os.cpus().length,
    ramTotalMb: Math.round(os.totalmem() / 1048576),
    node: process.version,
  };
  if (process.platform === 'win32') {
    try {
      env.windows = JSON.parse(runPowerShell('Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber | ConvertTo-Json -Compress'));
    } catch (error) {
      env.windowsError = String(error?.message || error);
    }
    try {
      const raw = runPowerShell("Get-CimInstance Win32_SoundDevice | Where-Object { $_.Status -eq 'OK' } | Select-Object -ExpandProperty Name");
      env.soundDevices = raw.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
    } catch (error) {
      env.soundDevicesError = String(error?.message || error);
    }
  }
  try {
    const raw = execFileSync('nvidia-smi', ['--query-gpu=name,driver_version,memory.total,temperature.gpu', '--format=csv,noheader,nounits'], {
      encoding: 'utf8', timeout: 8000, windowsHide: true,
    }).trim().split(/\r?\n/)[0];
    const parts = raw.split(',').map(part => part.trim());
    env.gpu = {
      name: parts[0], driver: parts[1], memoryTotalMb: Number(parts[2]), tempC: Number(parts[3]),
    };
  } catch (error) {
    env.gpuError = String(error?.message || error);
  }
  return env;
}

async function sampleProcesses() {
  const {stdout} = await execFileP('tasklist', ['/FO', 'CSV', '/NH'], {
    maxBuffer: 16 * 1024 * 1024, timeout: 15000, windowsHide: true,
  });
  const procs = [];
  for (const line of stdout.split(/\r?\n/)) {
    const m = /^"([^"]*)","(\d+)","[^"]*","[^"]*","([\d.,]+)\s*K"/.exec(line);
    if (!m) continue;
    const name = m[1];
    const lower = name.toLowerCase();
    if (!/^nai[-_]/i.test(lower) && lower !== 'msedgewebview2.exe' && !/^(vmmem|wsl)/i.test(lower)) continue;
    procs.push({name, pid: Number(m[2]), mem_kb: Math.round(Number(m[3].replace(/[,.]/g, '')))});
  }
  return procs;
}

async function sampleGpu() {
  const {stdout} = await execFileP('nvidia-smi', [
    '--query-gpu=memory.used,memory.total,utilization.gpu,temperature.gpu,power.draw',
    '--format=csv,noheader,nounits',
  ], {timeout: 8000, windowsHide: true});
  const parts = stdout.trim().split(/\r?\n/)[0].split(',').map(part => Number(part.trim()));
  if (parts.length < 5 || parts.some(n => !Number.isFinite(n))) return null;
  return {used_mb: parts[0], total_mb: parts[1], util: parts[2], temp_c: parts[3], power_w: parts[4]};
}

async function sampleSystem() {
  const sample = {t: now(), free_mb: Math.round(os.freemem() / 1048576), total_mb: Math.round(os.totalmem() / 1048576)};
  try {
    sample.procs = await sampleProcesses();
  } catch (error) {
    sample.procsError = String(error?.message || error);
  }
  try {
    sample.gpu = await sampleGpu();
  } catch (error) {
    sample.gpuError = String(error?.message || error);
  }
  return sample;
}

fs.mkdirSync(out, {recursive: true});
const dataRoot = path.resolve(dataRootArg ?? path.join(out, 'data'));
const libraryDir = path.resolve(libraryArg ?? path.join(out, 'library'));
fs.mkdirSync(dataRoot, {recursive: true});
if (!libraryArg) {
  fs.mkdirSync(libraryDir, {recursive: true});
  for (const [name, text] of Object.entries(LIBRARY_TEXTS)) fs.writeFileSync(path.join(libraryDir, name), text, 'utf8');
}
const libraryInfo = sentenceCounts(libraryDir);
const health = await ttsHealth();
console.log(`[tts] ${health.ok ? 'ok' : 'FAIL'} ${JSON.stringify(health.detail ?? health.error)}`);
if (!health.ok) {
  console.error('TTS health check failed; refusing to start the real-locally-voiced run.');
  process.exit(1);
}
if (!fs.existsSync(exe)) {
  console.error('executable missing: ' + exe);
  process.exit(1);
}

const port = await freePort();
const profileDir = path.join(out, 'webview2-profile');
fs.mkdirSync(profileDir, {recursive: true});
const extraArgs = (process.env.NAI_V561_WEBVIEW2_EXTRA_ARGS || '').trim();
const startedAt = now();
const stderrPath = path.join(out, 'exe.stderr.log');
fs.writeFileSync(stderrPath, '', 'utf8');
const child = spawn(exe, ['--data-root', dataRoot], {
  stdio: ['ignore', 'ignore', 'pipe'],
  env: {
    ...process.env,
    NAI_TRACE_VOICE: '1',
    LOCALAPPDATA: profileDir,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}${extraArgs ? ' ' + extraArgs : ''}`,
  },
});
if (child.stderr) child.stderr.on('data', chunk => fs.appendFileSync(stderrPath, chunk));
let exitInfo = null;
child.on('exit', (code, signal) => { exitInfo = {code, signal}; });

let cdp = null;
const samples = [];
const sysSamples = [];
const samplePath = path.join(out, 'samples.jsonl');
const sysPath = path.join(out, 'sys.jsonl');
fs.writeFileSync(samplePath, '', 'utf8');
fs.writeFileSync(sysPath, '', 'utf8');
let meta = {
  requestedSeconds: seconds, sampleMs, sysMs, startedAt, exe, dataRoot, libraryDir, libraryInfo,
  exeInfo: fileInfo(exe),
  build: gitBuildInfo(),
  environment: collectEnvironment(),
  ttsHealthy: health.ok,
  tts: health.detail ?? health.error,
};
let stopReason = 'requested';

try {
  const target = await waitForTarget(port, t => (t.url || '').includes('v561-voice'), 30000);
  try {
    const version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    meta.webview2 = {browser: version.Browser ?? null, userAgent: version['User-Agent'] ?? null};
  } catch (error) {
    meta.webview2Error = String(error?.message || error);
  }
  cdp = await Cdp.connect(target.webSocketDebuggerUrl);
  await waitForShell(cdp, 30000);

  meta.idleSys = await sampleSystem();
  const invoke = `(command, payload) => window.__TAURI__.core.invoke(command, payload)`;
  const setup = await cdp.evaluate(`(async () => {
    const invoke = ${invoke};
    const out = {};
    const call = async (key, command, payload) => {
      try { out[key] = await invoke(command, payload); } catch (e) { out[key + '_err'] = String(e); }
    };
    const config = {selection: 'sequential', on_exhaustion: 'rotate', default_weight: 1};
    await call('semantic', 'v561_semantic_settings', {request: {action: 'read'}});
    await call('config', 'v561_narrative_library', {request: {action: 'set-config', config}});
    await call('add', 'v561_narrative_library', {request: {action: 'add-reference', path: ${JSON.stringify(libraryDir)}, authorized_until_ms: null}});
    await call('refresh', 'v561_narrative_library', {request: {action: 'refresh'}});
    await call('inbox0', 'v561_live_inbox', {action: 'status'});
    await call('catalog0', 'v561_narrative_library', {request: {action: 'list'}});
    try { await invoke('v561_live_begin_library', {}); out.begin = 'ok'; } catch (e) { out.begin_err = String(e); }
    return out;
  })()`);
  fs.writeFileSync(path.join(out, 'setup.json'), JSON.stringify(setup, null, 2), 'utf8');
  if (setup.begin_err) {
    meta.startError = setup.begin_err;
    if (!keepGoing) throw new Error('v561_live_begin_library: ' + setup.begin_err);
  }
  meta.startHistory = setup.catalog0?.history ?? setup.refresh?.history ?? 0;
  meta.setup = setup;
  meta.textModelActive = setup.semantic?.active ?? null;
  meta.textModelCount = setup.semantic?.models ? Object.keys(setup.semantic.models).length : 0;
  const beginAt = now();
  meta.beginAt = beginAt;
  const deadline = beginAt + seconds * 1000;

  let lastError = null;
  let sysPending = null;
  let lastSysAt = 0;
  const queueSysSample = () => {
    if (sysPending) return;
    lastSysAt = now();
    sysPending = sampleSystem().then(sample => {
      sysSamples.push(sample);
      fs.appendFileSync(sysPath, JSON.stringify(sample) + '\n', 'utf8');
    }).catch(() => {}).finally(() => { sysPending = null; });
  };
  while (now() < deadline) {
    if (exitInfo) { meta.exitedEarly = exitInfo; break; }
    if (now() - lastSysAt >= sysMs) queueSysSample();
    let snapshot = null;
    for (let attempt = 0; attempt < 2 && !snapshot; attempt++) {
      try {
        snapshot = await cdp.evaluate(`(async () => {
          const invoke = ${invoke};
          const call = async (command, payload) => {
            for (let i = 0; i < 2; i++) {
              try { return await invoke(command, payload); } catch (e) { if (String(e) === 'BUSY' && i === 0) { await new Promise(r => setTimeout(r, 150)); continue; } throw e; }
            }
          };
          const inbox = await call('v561_live_inbox', {action: 'status'});
          const cat = await call('v561_narrative_library', {request: {action: 'list'}});
          return {t: Date.now(), inbox, cat};
        })()`, 20000);
      } catch (error) {
        lastError = String(error?.message || error);
        await sleep(500);
      }
    }
    if (!snapshot) {
      if (!keepGoing) { meta.sampleError = lastError; break; }
      await sleep(sampleMs);
      continue;
    }
    samples.push(snapshot);
    fs.appendFileSync(samplePath, JSON.stringify(snapshot) + '\n', 'utf8');
    if (snapshot.inbox?.narration?.failure) {
      stopReason = 'failure:' + snapshot.inbox.narration.failure;
      if (!keepGoing) break;
    }
    if (!snapshot.inbox?.narration && samples.length > 3 && stopReason === 'requested') {
      stopReason = 'narration-ended';
      if (!keepGoing) break;
    }
    const remain = deadline - now();
    if (remain > 0) await sleep(Math.min(sampleMs, Math.max(50, remain)));
  }
  meta.stopReason = stopReason;
  meta.elapsedMs = now() - beginAt;

  let stop = null;
  if (cdp) {
    try {
      stop = await cdp.evaluate(`(async () => {
        const invoke = ${invoke};
        const out = {};
        try { await invoke('v561_live_stop', {}); out.stop = 'ok'; } catch (e) { out.stop_err = String(e); }
        await new Promise(r => setTimeout(r, 2500));
        try { out.inbox = await invoke('v561_live_inbox', {action: 'status'}); } catch (e) { out.inbox_err = String(e); }
        try { out.catalog = await invoke('v561_narrative_library', {request: {action: 'list'}}); } catch (e) { out.catalog_err = String(e); }
        await new Promise(r => setTimeout(r, 2500));
        try { out.after = await invoke('v561_live_inbox', {action: 'status'}); } catch (e) { out.after_err = String(e); }
        try { out.catalogAfter = await invoke('v561_narrative_library', {request: {action: 'list'}}); } catch (e) { out.catalogAfter_err = String(e); }
        return out;
      })()`);
    } catch (error) {
      meta.stopError = String(error?.message || error);
    }
  }
  meta.stop = stop;
  if (sysPending) await sysPending;
  const finalSys = await sampleSystem();
  meta.finalSys = finalSys;
  sysSamples.push(finalSys);
  fs.appendFileSync(sysPath, JSON.stringify(finalSys) + '\n', 'utf8');
} catch (error) {
  meta.error = String(error?.message || error);
} finally {
  if (cdp) cdp.close();
  try {
    execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], {stdio: 'ignore'});
  } catch {}
}

meta.finishedAt = now();
const stderrText = fs.existsSync(stderrPath) ? fs.readFileSync(stderrPath, 'utf8') : '';
const analysis = assessBaseline(samples, sysSamples, meta, stderrText);
const result = {...meta, samples: samples.length, sysSamples: sysSamples.length, assessment: analysis};
fs.writeFileSync(path.join(out, 'baseline.json'), JSON.stringify(result, null, 2), 'utf8');
console.log(`[p8-baseline] ${analysis.ok ? 'ok' : 'FAIL'} ${JSON.stringify(summaryLine(analysis))}`);
console.log('result: ' + path.join(out, 'baseline.json'));
if (meta.error) console.error('error: ' + meta.error);
process.exitCode = analysis.ok ? 0 : 1;
