// 真机点验就绪门禁（只读；不启动验收、不修改任何 change/ACC 状态）。
// 用途：在开跑 run06 等真机点验前，先确认机器可判定的前置条件，
// 避免在没有开播/无操作员测试评论/采集器静默时启动 600s 空窗。
// 用法：node scripts/check-real-device-readiness.mjs [--seconds 15] [--root <dir>] [--port <n>]
// 退出码：0 READY（机器可判定项全过，仍需操作员人工确认）；1 BLOCKED；2 参数错误。
import net from 'node:net';
import {existsSync, readFileSync, statSync} from 'node:fs';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');

const args = process.argv.slice(2);
const flag = (name) => {
    const i = args.indexOf(name);
    return i >= 0 ? (args[i + 1] ?? null) : null;
};
const seconds = Number(flag('--seconds') ?? '15');
if (!Number.isFinite(seconds) || seconds <= 0 || seconds > 300) {
    console.error('--seconds must be in (0, 300]');
    process.exit(2);
}
const explicitPort = flag('--port') ? Number(flag('--port')) : null;
const rootArg = flag('--root') ?? process.env.NAI_SAME_ROOM_ROOT ?? null;
const programsDir = process.env.NAI_SAME_ROOM_PROGRAMS ?? join(repoRoot, 'target-windows', 'build', 'debug');
const ttsUrl = process.env.NAI_READINESS_TTS_URL ?? 'http://127.0.0.1:8080';
const portFile = process.env.NAI_DANMAKU_EVENT_PORT_FILE ?? 'E:/projects/danmaku/logs/.event_port';

const results = [];
const record = (name, ok, detail, blocking = true) => {
    results.push({name, ok, detail, blocking});
    const tag = ok ? 'PASS' : (blocking ? 'BLOCK' : 'WARN');
    console.log(`[${tag}] ${name}: ${detail}`);
};

const fetchJson = async (url) => {
    const res = await fetch(url, {signal: AbortSignal.timeout(4000)});
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return res.json();
};

// 1. 生产 TTS（12-12 起为 8080 + default_voice_preset，voices 空表属正常）
try {
    const health = await fetchJson(`${ttsUrl}/health`);
    if (health.status === 'ok' && health.backend === 'cuda') {
        let voicesNote = '';
        try {
            const v = await fetchJson(`${ttsUrl}/v1/audio/voices`);
            const list = Array.isArray(v) ? v : (Array.isArray(v.voices) ? v.voices : []);
            voicesNote = `; voices=${list.length}（空表正常，default_voice_preset 生效）`;
        } catch { voicesNote = '; voices 查询失败'; }
        record('audiocpp TTS', true, `${ttsUrl}/health ok cuda models=${health.models ?? '?'}${voicesNote}`);
    } else {
        record('audiocpp TTS', false, `${ttsUrl}/health 非预期: ${JSON.stringify(health)}`);
    }
} catch (e) {
    record('audiocpp TTS', false, `${ttsUrl}/health 不可达 (${e.message})；点验清单判据为 8080，勿与未启动的 50000 静态配置混淆`);
}

// 2. danmaku 端口发现：显式 --port > 端口文件 > 8796..8807 顺延窗口
const candidatePorts = [];
if (explicitPort) candidatePorts.push(explicitPort);
else {
    try {
        const p = Number(readFileSync(portFile, 'utf8').trim());
        if (Number.isInteger(p) && p > 0) candidatePorts.push(p);
    } catch { /* 端口文件不存在时走顺延窗口 */ }
    for (let p = 8796; p <= 8807; p++) if (!candidatePorts.includes(p)) candidatePorts.push(p);
}

const samplePort = (port, durationMs) => new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    let buffer = '';
    let lines = 0, parsed = 0, validEnvelope = 0, chats = 0, lastChat = '';
    let finished = false;
    const finish = () => {
        if (finished) return;
        finished = true;
        socket.destroy();
        resolve({port, lines, parsed, validEnvelope, chats, lastChat, connected: true});
    };
    socket.setTimeout(durationMs + 4000);
    socket.on('connect', () => setTimeout(finish, durationMs));
    socket.on('data', (chunk) => {
        buffer += chunk.toString('utf8');
        let i;
        while ((i = buffer.indexOf('\n')) >= 0) {
            const line = buffer.slice(0, i);
            buffer = buffer.slice(i + 1);
            if (!line.trim()) continue;
            lines += 1;
            try {
                const m = JSON.parse(line);
                parsed += 1;
                // 首行须含非空 platform，拒绝冒名/非 danmaku 端口（12-07 教训）
                if (m && typeof m.platform === 'string' && m.platform.trim().length > 0) validEnvelope += 1;
                // 非阻断诊断：采样窗内是否有真实 Chat（用于区分采集器静默与房间无评论）
                if (m && m.kind === 'Chat') {
                    chats += 1;
                    const nick = m.actor && typeof m.actor.nick === 'string' ? m.actor.nick : '';
                    const text = (m.data && typeof m.data.content === 'string') ? m.data.content : (typeof m.body === 'string' ? m.body : '');
                    lastChat = `${nick ? `${nick}: ` : ''}${text}`.slice(0, 80);
                }
            } catch { /* 非 JSON 行跳过 */ }
        }
    });
    socket.on('timeout', finish);
    socket.on('close', finish);
    socket.on('error', () => {
        if (finished) return;
        finished = true;
        resolve({port, lines: 0, parsed: 0, validEnvelope: 0, connected: false});
    });
});

let feed = null;
for (const port of candidatePorts) {
    const s = await samplePort(port, seconds * 1000);
    if (s.connected && s.validEnvelope > 0) { feed = s; break; }
    if (s.connected && !feed) feed = s; // 记住首个可连接但无有效信封的端口
}
if (feed && feed.validEnvelope > 0) {
    record('danmaku 事件流', true,
        `127.0.0.1:${feed.port} 采样 ${seconds}s：${feed.lines} 行 / ${feed.parsed} JSON / ${feed.validEnvelope} 条含 platform 的 v1 信封`);
    record('danmaku Chat 可见性', feed.chats > 0,
        feed.chats > 0
            ? `采样窗内 Chat ${feed.chats} 条（最近：${feed.lastChat}）；仍需操作员在窗口内发两条约定评论`
            : `采样窗内 0 条 Chat（仅进房/点赞等社交事件）；房间可能无人在发评论，启动前请确认操作员在房间就位`,
        false);
} else {
    const where = feed ? `127.0.0.1:${feed.port} 已监听但 ${seconds}s 内无含 platform 的有效信封` :
        `8796..8807 与端口文件均未发现有效监听`;
    record('danmaku 事件流', false, `${where}；房间可能未开播或采集器静默，禁止启动 run06 空窗`);
}

// 3. 验收数据根（run01 曾因未预创建在写 tts.json 处 NotFound 中止）
if (rootArg) {
    let ok = false, detail = '';
    try { ok = statSync(rootArg).isDirectory(); detail = `${rootArg} ${ok ? '已存在（可直接作为 NAI_SAME_ROOM_ROOT）' : '不是目录'}`; }
    catch { detail = `${rootArg} 不存在——启动前必须 mkdir -p（harness fs::write 不建父目录）`; }
    record('验收数据根', ok, detail);
} else {
    record('验收数据根', true, '未指定 --root / NAI_SAME_ROOM_ROOT（仅提示：run06 启动前须预创建隔离数据根）', false);
}

// 4. libtest 下的试听/音频输出子程序（无 NAI_SAME_ROOM_PROGRAMS 时会回退嵌入模式并无法派生真实播放）
{
    const needed = ['nai-audition-control.exe', 'nai-stream-audio-output.exe'];
    const missing = needed.filter((n) => !existsSync(join(programsDir, n)));
    record('试听/输出子程序', missing.length === 0,
        missing.length === 0
            ? `${programsDir} 含 ${needed.join(' + ')}`
            : `${programsDir} 缺少 ${missing.join(', ')}——需先构建对应产物或设置 NAI_SAME_ROOM_PROGRAMS`);
}

const blocked = results.some((r) => r.blocking && !r.ok);
console.log('\n人工确认项（机器不可判定）：房间实际开播 + 操作员在约定窗口内发出两条固定测试评论');
console.log('  1) 请做一次纯语音完播测试');
console.log('  2) 请做一次纯语音中途停止测试');
if (blocked) {
    console.log('\nRESULT: BLOCKED — 机器前置未满足，不要启动真机验收。');
    process.exit(1);
}
console.log('\nRESULT: READY（机器前置满足；仍需操作员就位后执行）');
if (rootArg) {
    console.log(`执行：NAI_SAME_ROOM_ROOT="${rootArg}" NAI_SAME_ROOM_PROGRAMS="${programsDir}" cargo test --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench --locked -- --ignored --exact same_room_acceptance::real_same_room_voice_receipt_and_stop --nocapture`);
    console.log('执行后必须看到 "running 1 test" 与 waiting_for_operator_comment；若是 "0 tests" 则命令未命中测试，严禁视为已验收。');
} else {
    console.log('执行前请预创建隔离数据根并传入 NAI_SAME_ROOM_ROOT（并确保 NAI_SAME_ROOM_PROGRAMS 指向含 nai-audition-control.exe 与 nai-stream-audio-output.exe 的目录），然后运行 same_room_acceptance::real_same_room_voice_receipt_and_stop（--exact 需带模块前缀）。');
}
process.exit(0);
