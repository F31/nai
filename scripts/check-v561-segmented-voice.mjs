import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, writeFile, unlink, rmdir} from 'node:fs/promises';
import {once} from 'node:events';
import {resolve, join} from 'node:path';
import {Command, Request, Event, Kind} from '../packages/contracts-ts/src/generated/studio/audition_control.ts';

// Explicit local playback only. Run from repo root with Node 22 --experimental-transform-types.
const mode = process.argv[2];
assert.ok(process.platform === 'win32' && ['complete', 'stop', 'cancel'].includes(mode));
const bin = resolve('target-windows/build/debug/nai-v561-voice-workbench.exe');
const dir = await mkdtemp(resolve('target-windows/tmp/voice-segments-'));
const config = join(dir, 'tts.json');
await writeFile(config, JSON.stringify({
    endpoint: 'http://127.0.0.1:8080/v1', deadline_ms: 45000, max_samples: 480000,
    lookahead: {max_sentence_samples: 240000, max_sentences: 8},
    provider: {audiocpp: {model: 'cosyvoice3', language: 'chinese', voice: ''}},
}));
const child = spawn(bin, ['--private-audition-control', '--config', config, '--audio-output', bin, '--sealed-sentence'],
    {windowsHide: true, env: {SystemRoot: process.env.SystemRoot, WINDIR: process.env.WINDIR}});
const closed = once(child, 'close');
const timeout = setTimeout(() => child.kill(), 50000);
let stopAt, result, buffer = Buffer.alloc(0);
function send(command, sequence, text = '') {
    const body = Request.encode(Request.create({version: 1, sequence, command, text})).finish();
    const length = Buffer.alloc(4);
    length.writeUInt32LE(body.length);
    child.stdin.write(Buffer.concat([length, body]));
}
try {
    send(Command.COMMAND_START, '1', '大家好，欢迎来到直播间。今天我们一起聊聊春天的风景。');
    for await (const bytes of child.stdout) {
        buffer = Buffer.concat([buffer, bytes]);
        while (buffer.length >= 4) {
            const n = buffer.readUInt32LE();
            assert.ok(n > 0 && n <= 4096);
            if (buffer.length < n + 4) break;
            const e = Event.decode(buffer.subarray(4, n + 4));
            buffer = buffer.subarray(n + 4);
            assert.equal(e.version, 1);
            assert.equal(e.taskId, '1');
            assert.equal(result, undefined);
            console.log(JSON.stringify({code:e.code, samples:e.samples, played:e.playedSamples, timing:e.timing}));
            if (mode === 'cancel') assert.notEqual(e.code, 'PLAYING');
            const duringPlayback = mode === 'stop' && e.code === 'PLAYING' && Number(e.playedSamples) > 0;
            const duringPreparation = mode === 'cancel' && e.code === 'PREPARING';
            if (!stopAt && (duringPlayback || duringPreparation)) {
                stopAt = performance.now();
                send(Command.COMMAND_STOP, '2');
            }
            if (!e.busy) {
                result = e;
                if (stopAt) console.log('stop_receipt_ms', Math.round(performance.now() - stopAt));
            }
        }
    }
    assert.equal((await closed)[0], 0);
    assert.equal(buffer.length, 0);
    if (mode === 'complete') {
        assert.equal(result.kind, Kind.KIND_COMPLETED);
        assert.equal(result.samples, result.playedSamples);
        assert.ok(Number(result.samples) > 144000 && Number(result.samples) <= 480000);
    } else {
        assert.ok(stopAt);
        assert.equal(result.requestSequence, '2');
        assert.equal(result.kind, Kind.KIND_CANCELLED);
    }
} finally {
    clearTimeout(timeout);
    if (child.exitCode === null) child.kill();
    await closed;
    await unlink(config);
    await rmdir(dir);
}
