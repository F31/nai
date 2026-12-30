// ACC-V561-TTS-02 真机取证（real-local-tts）：对本机 audiocpp CosyVoice3 合成含长句、
// 数字、型号与英文缩写的文本，落盘 WAV 与逐条 metrics（实际文本/音频/耗时/时长下界）。
// 仅采集证据，不改 registry、不判「错读」听感结论（听感由操作员复核录音后确认）。
// 用法：node scripts/check-v561-tts02-longtext-real.mjs [--endpoint http://127.0.0.1:8080/v1] [--out DIR]
import {createHash} from 'node:crypto';
import {mkdir, writeFile} from 'node:fs/promises';
import {resolve, join} from 'node:path';

const SAMPLE_RATE = 24000;
const MAX_SAMPLES = 480000;
const args = process.argv.slice(2);
const opt = (name, fallback) => {
    const i = args.indexOf(name);
    return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};
const endpoint = opt('--endpoint', 'http://127.0.0.1:8080/v1').replace(/\/$/, '');
const outDir = resolve(opt('--out', `target-windows/tmp/acc-tts02-${new Date().toISOString().replace(/[:.]/g, '-')}`));
const deadlineMs = Number(opt('--deadline-ms', '30000'));

// 与 crates/nai-runtime-core/src/tts.rs 的 minimum_samples/verify_duration 同口径：
// 只计字母数字字符，CJK 每字 6 个「十分之一毫秒」单位，其他 1 个，每单位 240 样本。
const isCjk = (cp) =>
    (cp >= 0x3040 && cp <= 0x30ff) || (cp >= 0x3400 && cp <= 0x4dbf) || (cp >= 0x4e00 && cp <= 0x9fff) ||
    (cp >= 0xac00 && cp <= 0xd7af) || (cp >= 0xf900 && cp <= 0xfaff);
const minimumSamples = (text) => {
    let units = 0;
    for (const ch of text) {
        if (!/[\p{L}\p{N}]/u.test(ch)) continue;
        units += isCjk(ch.codePointAt(0)) ? 6 : 1;
    }
    return units * 240;
};

const CASES = [
    {label: 'long-sentence', kind: '长句', text: '各位观众晚上好，欢迎来到今天的直播间，今晚我们一起聊聊数字人技术和直播场景里的应用。'},
    {label: 'numbers', kind: '数字', text: '今年是2026年12月30日，室温23.5度，在线人数12345人，优惠价99元。'},
    {label: 'model-names', kind: '型号', text: '这台显卡是 RTX 4090，搭配 FlashHead Lite 和 CosyVoice3 模型，通过 USB 3.0 接口连接主机。'},
    {label: 'abbreviations', kind: '英文缩写', text: '请打开 OBS，检查 GPU 占用和 AI 推理延迟，再把直播画面推流到抖音。'},
    {label: 'mixed', kind: '综合长句', text: '今天直播使用 RTX 4090 工作站，显存 24GB，运行 CosyVoice3 与 FlashHead Lite，请通过 OBS 窗口捕获推流，预计延迟低于 200 毫秒。'},
];
for (const c of CASES) {
    const n = [...c.text].length;
    if (n > 256 || Buffer.byteLength(c.text) > 1024) throw new Error(`case ${c.label} exceeds characters() bounds: ${n}`);
    if (c.text.split('').some((ch) => /\p{Cc}/u.test(ch) && ch !== '\n' && ch !== '\t')) throw new Error(`control char in ${c.label}`);
}

function parseWav(buf) {
    if (buf.length < 44 || buf.toString('ascii', 0, 4) !== 'RIFF' || buf.toString('ascii', 8, 12) !== 'WAVE') {
        throw new Error('not RIFF/WAVE');
    }
    let off = 12, fmt = null, data = null;
    while (off + 8 <= buf.length) {
        const id = buf.toString('ascii', off, off + 4);
        const size = buf.readUInt32LE(off + 4);
        const body = off + 8;
        if (body + size > buf.length) throw new Error(`chunk ${id} overruns buffer`);
        if (id === 'fmt ') {
            fmt = {
                format: buf.readUInt16LE(body), channels: buf.readUInt16LE(body + 2),
                sampleRate: buf.readUInt32LE(body + 4), bits: buf.readUInt16LE(body + 14),
            };
        } else if (id === 'data') {
            data = {offset: body, size};
        }
        off = body + size + (size % 2);
    }
    if (!fmt || !data) throw new Error('missing fmt/data chunk');
    return {fmt, data};
}

const health = await (await fetch(`${endpoint.replace(/\/v1$/, '')}/health`)).json();
if (health.status !== 'ok') throw new Error(`audiocpp health not ok: ${JSON.stringify(health)}`);
await mkdir(outDir, {recursive: true});

const items = [];
let failed = 0;
for (const [index, c] of CASES.entries()) {
    const body = {model: 'cosyvoice3', input: c.text, voice: '', language: 'chinese', response_format: 'wav'};
    const started = performance.now();
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), deadlineMs);
    let res, ab, wallMs;
    try {
        res = await fetch(`${endpoint}/audio/speech`, {
            method: 'POST', headers: {'content-type': 'application/json'},
            body: JSON.stringify(body), signal: controller.signal,
        });
        ab = Buffer.from(await res.arrayBuffer());
        wallMs = performance.now() - started;
    } finally {
        clearTimeout(timer);
    }
    if (res.status !== 200) throw new Error(`${c.label}: HTTP ${res.status}`);
    const wav = parseWav(ab);
    const samples = wav.data.size / 2;
    const durationMs = (samples / wav.fmt.sampleRate) * 1000;
    const minSamples = minimumSamples(c.text);
    const formatOk = wav.fmt.format === 1 && wav.fmt.channels === 1 && wav.fmt.sampleRate === SAMPLE_RATE && wav.fmt.bits === 16;
    const notTruncated = samples > 0 && samples >= minSamples;
    const withinCap = samples <= MAX_SAMPLES;
    const file = join(outDir, `${String(index + 1).padStart(2, '0')}-${c.label}.wav`);
    await writeFile(file, ab);
    const item = {
        label: c.label, kind: c.kind, text: c.text, chars: [...c.text].length,
        file, bytes: ab.length, sha256: createHash('sha256').update(ab).digest('hex'),
        format: wav.fmt, samples, durationMs: Math.round(durationMs), wallMs: Math.round(wallMs),
        minSamples, minDurationMs: Math.round((minSamples / SAMPLE_RATE) * 1000),
        samplesPerMin: Number((samples / Math.max(1, minSamples)).toFixed(2)),
        formatOk, notTruncated, withinCap,
    };
    items.push(item);
    if (!(formatOk && notTruncated && withinCap)) failed += 1;
    console.log(`[tts02] ${c.label} ok=${formatOk && notTruncated && withinCap} bytes=${item.bytes} samples=${samples} duration_ms=${item.durationMs} wall_ms=${item.wallMs} min_samples=${minSamples}`);
}

const report = {
    acceptance: 'ACC-V561-TTS-02', kind: 'real-local-tts', at: new Date().toISOString(),
    endpoint, health, sampleRate: SAMPLE_RATE, maxSamples: MAX_SAMPLES, cases: CASES.length,
    passed: CASES.length - failed, failed, items,
};
await writeFile(join(outDir, 'metrics.json'), JSON.stringify(report, null, 2));
console.log(`[tts02] ${failed === 0 ? 'ok' : 'failed'} passed=${report.passed}/${report.cases} out=${outDir}`);
process.exit(failed === 0 ? 0 : 1);
