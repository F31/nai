// danmaku 本机事件流只读采样（TCP JSON Lines，danmaku v1 统一信封）。
// 用途：核对 NAI 适配器对信封（v/id/ts/platform/kind/room/actor/data/settled/body）
// 的解析假设；只记录结构（键名/值类型/长度），不落昵称、UID、正文等观众数据。
// 用法：node scripts/danmaku-sample.mjs [--seconds N] [--port 8796] [--out path]
// 退出码：0 正常结束；2 无法连接（danmaku 未在监听）。
import net from 'node:net';
import {mkdirSync, writeFileSync} from 'node:fs';
import {dirname} from 'node:path';

const args = process.argv.slice(2);
const flag = (name, fallback) => {
    const i = args.indexOf(name);
    return i >= 0 ? args[i + 1] : fallback;
};
const seconds = Number(flag('--seconds', '60'));
const out = flag('--out', null);
const port = Number(flag('--port', '8796'));

const kinds = new Map();
let lines = 0;
let parsed = 0;
const samples = [];
const started = new Date();
let done = false;

const topLevelKeys = ['v', 'id', 'ts', 'platform', 'kind', 'room', 'actor', 'data', 'settled', 'body'];

const redact = (value) => {
    if (value === null) return 'null';
    if (typeof value === 'string') return `str(${value.length})`;
    if (typeof value === 'number') return 'num';
    if (typeof value === 'boolean') return 'bool';
    if (Array.isArray(value)) return `array(${value.length})`;
    if (typeof value === 'object') {
        return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, redact(v)]));
    }
    return typeof value;
};

const record = (message) => {
    const kind = typeof message.kind === 'string' ? message.kind : '(no-kind)';
    const entry = kinds.get(kind) ?? {
        count: 0,
        dataKeys: new Set(),
        topLevel: Object.fromEntries(topLevelKeys.map((key) => [key, 0])),
    };
    entry.count += 1;
    for (const key of topLevelKeys) {
        if (message[key] !== undefined && message[key] !== null) entry.topLevel[key] += 1;
    }
    if (message.data && typeof message.data === 'object') {
        for (const key of Object.keys(message.data)) entry.dataKeys.add(key);
    }
    kinds.set(kind, entry);
    if (samples.length < 3) samples.push(redact(message));
};

const finish = (socket) => {
    if (done) return;
    done = true;
    socket.destroy();
    const summary = {
        started: started.toISOString(),
        seconds,
        lines,
        parsed,
        kinds: Object.fromEntries([...kinds.entries()].map(([kind, entry]) => [kind, {
            count: entry.count,
            dataKeys: [...entry.dataKeys].sort(),
            topLevel: entry.topLevel,
        }])),
        samples,
    };
    const text = JSON.stringify(summary, null, 2);
    console.log(text);
    if (out) {
        mkdirSync(dirname(out), {recursive: true});
        writeFileSync(out, text + '\n');
        console.log(`written: ${out}`);
    }
    process.exit(0);
};

const socket = net.connect(port, '127.0.0.1');
socket.setTimeout(seconds * 1000 + 5000);
let buffer = '';
socket.on('connect', () => console.error(`connected 127.0.0.1:${port}, sampling ${seconds}s (structure only)`));
socket.on('data', (chunk) => {
    buffer += chunk.toString('utf8');
    let index;
    while ((index = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0, index);
        buffer = buffer.slice(index + 1);
        if (!line.trim()) continue;
        lines += 1;
        try {
            record(JSON.parse(line));
            parsed += 1;
        } catch { /* 非 JSON 行跳过 */ }
    }
});
socket.on('timeout', () => finish(socket));
socket.on('error', (error) => {
    console.error(`cannot connect 127.0.0.1:${port} (${error.code ?? error.message}). 采集器未在监听，请先启动 danmaku 事件流。`);
    process.exit(2);
});
socket.on('close', () => finish(socket));
setTimeout(() => finish(socket), seconds * 1000);
