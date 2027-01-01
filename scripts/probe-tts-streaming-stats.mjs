// 本机 audio.cpp 流式 TTS 只读采样与分位统计：对 /v1/audio/speech 发起 pcm+sse 请求，
// 记录每轮增量到达时序并换算成首包、封口、实时倍率、预填干涸等指标，输出 p50/p90/p95/max。
// 仅调用本地 TTS 的 /v1/models 与 /v1/audio/speech，不改配置、数据根、生产代码或验收台账；
// 不播放音频、不重试、不落盘 PCM 内容，也不替代真实直播场次证据。
//
// 用法：
//   node scripts/probe-tts-streaming-stats.mjs [--endpoint http://127.0.0.1:50004/v1]
//     [--model qwen3-base-stream] [--text "…"] [--attempts 12] [--max-tokens 120]
//     [--prefill 2400 --prefill 28800 --prefill 48000] [--timeout 60] [--out DIR]
//
// 口径与 ADR 0224 / ADR 0225 一致：固定 24 kHz；首包 = 首个 delta 到达；封口 = speech.audio.done；
// 实时倍率 = 音频时长 / (封口 - 首包)；预填就绪沿用 nai_media_core::stream_pcm::prefill_ready
// （received >= target 或 wait >= target/24000 s 或 sealed，wait 从首包起算）；
// 干涸 = 按该起点起播后相邻到达之间缓冲见底的毫秒数（从首包立即起播即 immediateDryMs）。
// 分位为最近秩序统计量：升序第 ceil(p/100 * n) 个（1 起），不插值。
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';

const SAMPLE_RATE_HZ = 24000;
const DEFAULT_TEXT = '你好，这是流式语音合成测试，用来测量增量到达的节奏与设备预填的覆盖。';
const args = process.argv.slice(2);
const values = (name) => {
    const out = [];
    for (let i = 0; i < args.length; i++) if (args[i] === name && args[i + 1]) out.push(args[++i]);
    return out;
};
const opt = (name, fallback) => values(name)[0] ?? fallback;
const integer = (name, fallback, min, max) => {
    const raw = opt(name, String(fallback));
    if (!/^\d+$/.test(raw)) throw new Error(`${name} must be an integer in ${min}..=${max}, got ${raw}`);
    const value = Number(raw);
    if (value < min || value > max) throw new Error(`${name} must be an integer in ${min}..=${max}, got ${raw}`);
    return value;
};

const endpoint = opt('--endpoint', 'http://127.0.0.1:50004/v1').replace(/\/$/, '');
const model = opt('--model', 'qwen3-base-stream');
const text = opt('--text', DEFAULT_TEXT);
const attempts = integer('--attempts', 12, 1, 60);
const maxTokens = integer('--max-tokens', 120, 1, 2048);
const timeoutSeconds = integer('--timeout', 60, 1, 600);
const prefills = (values('--prefill').length ? values('--prefill') : ['2400', '28800', '48000']).map((raw) => {
    if (!/^\d+$/.test(raw) || Number(raw) < 1 || Number(raw) > 96000) {
        throw new Error(`--prefill must be an integer in 1..=96000, got ${raw}`);
    }
    return Number(raw);
});
const outDir = resolve(opt('--out', `target-windows/tmp/tts-streaming-stats-${new Date().toISOString().replace(/[:.]/g, '-')}`));
if (!/^http:\/\/[^/@?#]+(\/[^?#]*)?$/.test(endpoint)) throw new Error(`--endpoint must be a plain HTTP origin/path without credentials or query, got ${endpoint}`);
if (!text.trim() || Buffer.byteLength(text) > 1024) throw new Error('--text must be non-empty and <= 1024 bytes');

// 与 audiocpp.rs::check 同口径：声明 streaming 的条目必须由 /models 的 mode 背书，否则不测。
async function modelEntry() {
    const response = await fetch(`${endpoint}/models`, {signal: AbortSignal.timeout(10000)});
    if (!response.ok) throw new Error(`GET ${endpoint}/models -> HTTP ${response.status}`);
    const listed = await response.json();
    const entry = (listed?.data ?? []).find((item) => item?.id === model);
    if (!entry) throw new Error(`model ${model} is not listed by ${endpoint}/models`);
    if (entry.mode !== 'streaming') {
        throw new Error(`model ${model} reports mode=${entry.mode}; streaming requests need mode=streaming, refusing to measure`);
    }
    return entry;
}

const round = (value, digits = 0) => {
    if (value === null || value === undefined || !Number.isFinite(value)) return null;
    const factor = 10 ** digits;
    return Math.round(value * factor) / factor;
};

// 最近秩序统计量：升序第 ceil(p/100*n) 个（1 起），不插值。
function percentile(sorted, p) {
    if (sorted.length === 0) return null;
    const rank = Math.max(1, Math.ceil((p / 100) * sorted.length));
    return sorted[Math.min(sorted.length, rank) - 1];
}
function describe(samples, digits = 0) {
    const sorted = samples.filter((value) => Number.isFinite(value)).sort((a, b) => a - b);
    if (sorted.length === 0) return null;
    return {
        count: sorted.length,
        min: round(sorted[0], digits),
        p50: round(percentile(sorted, 50), digits),
        p90: round(percentile(sorted, 90), digits),
        p95: round(percentile(sorted, 95), digits),
        max: round(sorted[sorted.length - 1], digits),
    };
}

// 按 nai_media_core::stream_pcm::prefill_ready 重放：接受首块后，满足「已收 >= 目标」、
// 「距首包 >= 目标时长」或「已封口」中最先者开始起播；干涸按起播后相邻到达之间缓冲见底计。
function simulatePrefill(arrivals, sealMs, prefill) {
    const waitMs = (prefill / SAMPLE_RATE_HZ) * 1000;
    const firstMs = arrivals[0][0];
    let start = arrivals.findIndex(([t, received]) => received >= prefill || t - firstMs >= waitMs || t >= sealMs);
    if (start < 0) start = arrivals.length - 1;
    const [startMs, startSamples] = arrivals[start];
    let dryMs = 0;
    for (let k = start + 1; k < arrivals.length; k++) {
        const [t, received] = arrivals[k];
        const played = ((t - startMs) / 1000) * SAMPLE_RATE_HZ;
        const buffered = received - startSamples - played;
        if (buffered < 0) dryMs = Math.max(dryMs, (-buffered / SAMPLE_RATE_HZ) * 1000);
    }
    return {startMs: round(startMs), leadInMs: round((startSamples / SAMPLE_RATE_HZ) * 1000), dryMs: round(dryMs)};
}

function summarizeArrivals(arrivals, sealMs) {
    let dryMs = 0;
    for (let k = 1; k < arrivals.length; k++) {
        const [t, received] = arrivals[k];
        const played = ((t - arrivals[0][0]) / 1000) * SAMPLE_RATE_HZ;
        const buffered = received - arrivals[0][1] - played;
        if (buffered < 0) dryMs = Math.max(dryMs, (-buffered / SAMPLE_RATE_HZ) * 1000);
    }
    const prefillsOut = {};
    for (const prefill of prefills) prefillsOut[prefill] = simulatePrefill(arrivals, sealMs, prefill);
    return {immediateDryMs: round(dryMs), prefills: prefillsOut};
}

async function measure(index) {
    const started = performance.now();
    const response = await fetch(`${endpoint}/audio/speech`, {
        method: 'POST',
        headers: {'content-type': 'application/json'},
        body: JSON.stringify({
            model,
            voice: '',
            input: text,
            language: 'chinese',
            response_format: 'pcm',
            stream_format: 'sse',
            max_tokens: maxTokens,
        }),
        signal: AbortSignal.timeout(timeoutSeconds * 1000),
    });
    if (!response.ok) {
        const body = (await response.text().catch(() => '')).slice(0, 200);
        return {index, ok: false, error: `HTTP ${response.status}`, body};
    }
    const contentType = response.headers.get('content-type') ?? '';
    if (!contentType.startsWith('text/event-stream')) {
        return {index, ok: false, error: `content-type ${contentType || '(missing)'}`};
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let pending = '';
    let samples = 0;
    let deltas = 0;
    let leadSamples = null;
    let firstMs = null;
    let sealMs = null;
    let finished = false;
    let failure = null;
    const arrivals = [];
    while (!finished) {
        const {value, done} = await reader.read();
        if (done) break;
        pending += decoder.decode(value, {stream: true});
        let newline;
        while ((newline = pending.indexOf('\n')) >= 0) {
            const line = pending.slice(0, newline).trim();
            pending = pending.slice(newline + 1);
            if (!line.startsWith('data:')) continue;
            const payload = line.slice(5).trim();
            const t = performance.now() - started;
            if (payload === '[DONE]') {
                if (sealMs === null) failure ??= 'DONE before speech.audio.done';
                finished = true;
                break;
            }
            let event;
            try {
                event = JSON.parse(payload);
            } catch {
                failure ??= 'non-JSON event payload';
                continue;
            }
            if (event?.type === 'speech.audio.delta') {
                if (sealMs !== null) {
                    failure ??= 'delta after receipt';
                    continue;
                }
                const pcm = Buffer.from(String(event.audio ?? ''), 'base64');
                if (pcm.length === 0 || pcm.length % 2 !== 0) {
                    failure ??= 'empty or odd-length delta';
                    continue;
                }
                if (firstMs === null) firstMs = t;
                if (leadSamples === null) {
                    let zeroes = 0;
                    while (zeroes * 2 + 1 < pcm.length && pcm[zeroes * 2] === 0 && pcm[zeroes * 2 + 1] === 0) zeroes += 1;
                    if (zeroes < pcm.length / 2) leadSamples = samples + zeroes;
                }
                deltas += 1;
                samples += pcm.length / 2;
                arrivals.push([round(t), samples]);
            } else if (event?.type === 'speech.audio.done') {
                if (sealMs !== null) failure ??= 'duplicate receipt';
                else sealMs = t;
            } else if (event?.type === 'error') {
                failure ??= 'error event';
            }
        }
    }
    if (failure === null && sealMs === null) failure = 'EOF without speech.audio.done';
    if (failure === null && deltas === 0) failure = 'receipt without audio';
    const wallMs = performance.now() - started;
    if (failure !== null) return {index, ok: false, error: failure, samples, deltas};
    const audioMs = (samples / SAMPLE_RATE_HZ) * 1000;
    const firstBlockMs = (arrivals[0][1] / SAMPLE_RATE_HZ) * 1000;
    return {
        index,
        ok: true,
        // 首块应等于 1 个 80 ms codec frame（1 920 样本）；形状漂移时该读数会随之变化。
        firstBlockSamples: arrivals[0][1],
        firstBlockMs: round(firstBlockMs),
        ttftMs: round(firstMs),
        sealMs: round(sealMs),
        wallMs: round(wallMs),
        audioMs: round(audioMs),
        rtFactor: sealMs > firstMs ? round(audioMs / (sealMs - firstMs), 2) : null,
        deltas,
        samples,
        leadSamples,
        lastDeltaMs: arrivals[arrivals.length - 1][0],
        ...summarizeArrivals(arrivals, sealMs),
        arrivals,
    };
}

const entry = await modelEntry();
const startedUnix = Date.now() / 1000;
const runs = [];
for (let i = 1; i <= attempts; i++) {
    try {
        const run = await measure(i);
        runs.push(run);
        if (run.ok) {
            console.log(
                `run ${i}/${attempts} ok ttft=${run.ttftMs}ms seal=${run.sealMs}ms audio=${run.audioMs}ms ` +
                    `rt=${run.rtFactor} deltas=${run.deltas} immediateDry=${run.immediateDryMs}ms`,
            );
        } else {
            console.log(`run ${i}/${attempts} failed ${run.error}`);
        }
    } catch (error) {
        runs.push({index: i, ok: false, error: error?.name === 'TimeoutError' ? `timeout ${timeoutSeconds}s` : String(error?.message ?? error)});
        console.log(`run ${i}/${attempts} failed ${runs[runs.length - 1].error}`);
    }
}
const finishedUnix = Date.now() / 1000;
const ok = runs.filter((run) => run.ok);
const summary = {
    count: ok.length,
    failed: runs.length - ok.length,
    ttftMs: describe(ok.map((run) => run.ttftMs)),
    sealMs: describe(ok.map((run) => run.sealMs)),
    wallMs: describe(ok.map((run) => run.wallMs)),
    audioMs: describe(ok.map((run) => run.audioMs)),
    rtFactor: describe(ok.map((run) => run.rtFactor), 2),
    deltas: describe(ok.map((run) => run.deltas)),
    leadSamples: describe(ok.map((run) => run.leadSamples)),
    immediateDryMs: describe(ok.map((run) => run.immediateDryMs)),
    immediateDryRuns: ok.filter((run) => run.immediateDryMs > 0).length,
    prefills: {},
};
for (const prefill of prefills) {
    summary.prefills[prefill] = {
        dryRuns: ok.filter((run) => run.prefills[prefill].dryMs > 0).length,
        startMs: describe(ok.map((run) => run.prefills[prefill].startMs)),
        leadInMs: describe(ok.map((run) => run.prefills[prefill].leadInMs)),
        dryMs: describe(ok.map((run) => run.prefills[prefill].dryMs)),
    };
}
const evidence = {
    tool: 'probe-tts-streaming-stats',
    endpoint,
    model,
    modelMode: entry.mode,
    family: entry.family ?? null,
    text,
    maxTokens,
    attempts,
    timeoutSeconds,
    sampleRateHz: SAMPLE_RATE_HZ,
    prefills,
    startedUnix,
    finishedUnix,
    summary,
    runs,
};
await mkdir(outDir, {recursive: true});
const evidencePath = join(outDir, 'tts-streaming-stats.json');
await writeFile(evidencePath, `${JSON.stringify(evidence, null, 2)}\n`, 'utf8');
const line = (name, stat) => (stat ? `${name} min=${stat.min} p50=${stat.p50} p90=${stat.p90} p95=${stat.p95} max=${stat.max}` : `${name} (none)`);
console.log(`model=${model} mode=${entry.mode} ok=${summary.count}/${attempts} failed=${summary.failed}`);
console.log(line('ttftMs', summary.ttftMs));
console.log(line('sealMs', summary.sealMs));
console.log(line('audioMs', summary.audioMs));
console.log(line('rtFactor', summary.rtFactor));
console.log(line('deltas', summary.deltas));
console.log(`immediateDryRuns=${summary.immediateDryRuns}/${summary.count} ` + line('immediateDryMs', summary.immediateDryMs));
for (const prefill of prefills) {
    const stat = summary.prefills[prefill];
    console.log(
        `prefill=${prefill} (${round((prefill / SAMPLE_RATE_HZ) * 1000)}ms) dryRuns=${stat.dryRuns}/${summary.count} ` +
            line('dryMs', stat.dryMs) +
            ' ' +
            line('startMs', stat.startMs),
    );
}
console.log(`evidence=${evidencePath}`);
