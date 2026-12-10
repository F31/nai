import {openSync, readSync, closeSync} from 'node:fs';
import {pathToFileURL} from 'node:url';

const MAX_BYTES = 64 * 1024;
const MAX_EVENTS = 64;
const syntheticId = /^fixture-[a-zA-Z0-9_-]{1,48}$/;

export function normalizeFixture(raw) {
    if (Buffer.byteLength(raw) > MAX_BYTES) throw new Error('FIXTURE_TOO_LARGE');
    const batch = JSON.parse(raw);
    if (batch?.type !== 'event' || batch.eventName !== 'OPEN_LIVE_DATA'
        || !Array.isArray(batch.params?.payload) || batch.params.payload.length > MAX_EVENTS) {
        throw new Error('FIXTURE_SHAPE_INVALID');
    }
    const comments = new Map();
    for (const item of batch.params.payload) {
        if (item?.msg_type_str !== 'live_comment') continue;
        if (item.msg_type !== 2 || typeof item.msg_id !== 'string' || typeof item.sec_open_id !== 'string'
            || !syntheticId.test(item.msg_id) || !syntheticId.test(item.sec_open_id)
            || !Number.isSafeInteger(item.timestamp) || item.timestamp <= 0
            || typeof item.content !== 'string' || !item.content.trim()
            || Array.from(item.content).length > 256 || /\p{Cc}/u.test(item.content)) {
            throw new Error('FIXTURE_COMMENT_INVALID');
        }
        if (!comments.has(item.msg_id)) {
            comments.set(item.msg_id, {
                source: 'douyin_companion_fixture',
                eventId: item.msg_id,
                participant: item.sec_open_id,
                sentAtMs: item.timestamp,
                text: item.content.trim(),
            });
        }
    }
    return Array.from(comments.values());
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    try {
        const buffer = Buffer.alloc(MAX_BYTES + 1);
        const file = process.argv.length === 3 ? openSync(process.argv[2], 'r') : null;
        if (file === null) throw new Error('FIXTURE_FILE_REQUIRED');
        try {
            let length = 0;
            while (length < buffer.length) {
                const read = readSync(file, buffer, length, buffer.length - length, null);
                if (read === 0) break;
                length += read;
            }
            if (length > MAX_BYTES) throw new Error('FIXTURE_TOO_LARGE');
            const raw = new TextDecoder('utf-8', {fatal: true}).decode(buffer.subarray(0, length));
            process.stdout.write(JSON.stringify(normalizeFixture(raw), null, 2) + '\n');
        } finally { closeSync(file); }
    } catch (error) {
        process.stderr.write((/^FIXTURE_[A-Z_]+$/.test(error?.message) ? error.message : 'FIXTURE_READ_INVALID') + '\n');
        process.exitCode = 1;
    }
}
