// 本机 CosyVoice3 短句塌缩只读诊断：检测 provider 输出是否有效发声，以及同文本是否确定性。
// 仅调用本地 TTS 的 /health 与 /v1/audio/speech，不改配置、数据根、生产代码或验收台账；
// 不判「错读」听感结论，也不替代真实直播场次证据。
//
// 用法：
//   node scripts/diagnose-tts-collapse.mjs [--endpoint http://127.0.0.1:8080/v1]
//     [--attempts 3] [--text "好" --text "晚上好呀"] [--out DIR]
//
// 判定口径与 crates/nai-runtime-core/src/tts.rs、adapters/llm-openai/src/audiocpp.rs 一致：
// minimum_samples 只计字母数字，CJK 每字 60 ms、其他每字 10 ms @24 kHz；
// trim_silence 阈值 500、两侧各保留 1200 样本，全静音片段原样保留；
// trimmed < minimum_samples 对应 WORKBENCH_ERROR_TRUNCATED。
import {mkdir, writeFile} from 'node:fs/promises';
import {resolve} from 'node:path';

const args = process.argv.slice(2);
const values = (name) => {
    const out = [];
    for (let i = 0; i < args.length; i++) if (args[i] === name && args[i + 1]) out.push(args[++i]);
    return out;
};
const opt = (name, fallback) => values(name)[0] ?? fallback;
const endpoint = opt('--endpoint', 'http://127.0.0.1:8080/v1').replace(/\/$/, '');
const origin = endpoint.replace(/\/v1$/, '');
const attempts = Number(opt('--attempts', '3'));
const texts = values('--text').length ? values('--text') : [
    '好', '不', '嗯', '哈哈', '好的', '谢谢', '晚安', '你好',
    '晚上好', '来啦', '没问题', '晚上好呀', '今天过得怎么样呀',
];
if (!Number.isInteger(attempts) || attempts < 1 || attempts > 20) {
    throw new Error(`--attempts must be an integer in 1..=20, got ${attempts}`);
}
if (texts.some((t) => !t.trim() || [...t].length > 256 || Buffer.byteLength(t) > 1024)) {
    throw new Error('each --text must be non-empty, <= 256 chars and <= 1024 bytes');
}

// 与 nai_runtime_core::tts::minimum_samples 同口径。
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

function decodeWav(buf) {
    if (buf.length < 44 || buf.toString('ascii', 0, 4) !== 'RIFF' || buf.toString('ascii', 8, 12) !== 'WAVE') {
        return {error: 'not RIFF/WAVE'};
    }
    let off = 12, fmt = null, data = null;
    while (off + 8 <= buf.length) {
        const id = buf.toString('ascii', off, off + 4);
        const size = buf.readUInt32LE(off + 4);
        const body = off + 8;
        if (body + size > buf.length) return {error: `chunk ${id} overruns buffer`};
        if (id === 'fmt ') {
            fmt = {
                channels: buf.readUInt16LE(body + 2),
                sampleRate: buf.readUInt32LE(body + 4),
                bits: buf.readUInt16LE(body + 14),
            };
        } else if (id === 'data') {
            data = {offset: body, size};
        }
        off = body + size + (size % 2);
    }
    if (!fmt || !data) return {error: 'missing fmt/data chunk'};
    if (fmt.sampleRate !== 24000 || fmt.bits !== 16 || fmt.channels !== 1) {
        return {error: `unexpected pcm shape ${JSON.stringify(fmt)}`};
    }
    const count = Math.floor(data.size / 2);
    const pcm = new Int16Array(count);
    for (let i = 0; i < count; i++) pcm[i] = buf.readInt16LE(data.offset + i * 2);
    return {pcm};
}

// 与 adapters/llm-openai/src/audiocpp.rs::trim_silence 同口径。
function trimSilence(pcm) {
    const threshold = 500, pad = 1200;
    let first = -1, last = -1, peak = 0;
    for (let i = 0; i < pcm.length; i++) {
        const v = Math.abs(pcm[i]);
        if (v > peak) peak = v;
        if (v > threshold) {
            if (first < 0) first = i;
            last = i;
        }
    }
    if (first < 0) return {trimmed: pcm.length, peak, silent: true};
    const start = Math.max(0, first - pad);
    const end = Math.min(pcm.length, last + pad + 1);
    return {trimmed: end - start, peak, silent: false};
}

const health = await (await fetch(`${origin}/health`)).json();
if (health.status !== 'ok') throw new Error(`audiocpp health not ok: ${JSON.stringify(health)}`);

const items = [];
for (const text of texts) {
    const floor = minimumSamples(text);
    const samples = [];
    for (let i = 0; i < attempts; i++) {
        const body = {model: 'cosyvoice3', input: text, voice: '', language: 'chinese', response_format: 'wav'};
        const res = await fetch(`${endpoint}/audio/speech`, {
            method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(body),
        });
        const buf = Buffer.from(await res.arrayBuffer());
        const decoded = decodeWav(buf);
        if (decoded.error) {
            samples.push({status: res.status, error: decoded.error, truncated: true});
            continue;
        }
        const trimmed = trimSilence(decoded.pcm);
        samples.push({
            status: res.status,
            raw_samples: decoded.pcm.length,
            trimmed_samples: trimmed.trimmed,
            peak: trimmed.peak,
            all_below_silence_threshold: trimmed.silent,
            truncated: trimmed.trimmed < floor,
        });
    }
    const deterministic = samples.every((s) => s.error
        ? s.error === samples[0].error
        : s.trimmed_samples === samples[0].trimmed_samples && s.peak === samples[0].peak);
    items.push({
        text, minimum_samples: floor, deterministic,
        collapsed_attempts: samples.filter((s) => s.truncated).length,
        attempts: samples,
    });
}

const result = {
    endpoint,
    health,
    attempts_per_text: attempts,
    texts: items.length,
    collapsed_texts: items.filter((i) => i.collapsed_attempts > 0).map((i) => i.text),
    deterministic_texts: items.filter((i) => i.deterministic).map((i) => i.text),
    items,
};
console.log(JSON.stringify({
    texts: result.texts,
    attempts_per_text: attempts,
    collapsed_texts: result.collapsed_texts,
    deterministic_texts: result.deterministic_texts.length,
    rows: items.map((i) => ({
        text: i.text, floor: i.minimum_samples, collapsed: i.collapsed_attempts,
        deterministic: i.deterministic,
        samples: i.attempts.map((a) => a.error ? a.error : `${a.trimmed_samples}@${a.peak}`),
    })),
}, null, 2));
const out = opt('--out', '');
if (out) {
    const dir = resolve(out);
    await mkdir(dir, {recursive: true});
    await writeFile(
        `${dir}/diagnose-tts-collapse.json`,
        `${JSON.stringify(result, null, 2)}\n`,
        'utf8',
    );
}
