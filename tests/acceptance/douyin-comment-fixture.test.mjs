import assert from 'node:assert/strict';
import test from 'node:test';
import {normalizeFixture} from '../../scripts/v60-douyin-comment-fixture.mjs';

const comment = {
    msg_type: 2, msg_type_str: 'live_comment', msg_id: 'fixture-one',
    sec_open_id: 'fixture-viewer', timestamp: 1711939362000, content: '  容量是多少？ ',
    nickname: 'ignored', avatar_url: 'ignored',
};
const batch = (...payload) => JSON.stringify({type: 'event', eventName: 'OPEN_LIVE_DATA', params: {payload}});

test('keeps one comment and strips display metadata', () => {
    assert.deepEqual(normalizeFixture(batch(comment, comment, {msg_type_str: 'live_like'})), [{
        source: 'douyin_companion_fixture', eventId: 'fixture-one', participant: 'fixture-viewer',
        sentAtMs: 1711939362000, text: '容量是多少？',
    }]);
});

test('rejects nonfixture identifiers and out-of-bounds input', () => {
    assert.throws(() => normalizeFixture(batch({...comment, sec_open_id: 'production-id'})), /FIXTURE_COMMENT_INVALID/);
    assert.throws(() => normalizeFixture(batch(...Array(65).fill({}))), /FIXTURE_SHAPE_INVALID/);
    assert.throws(() => normalizeFixture(batch({...comment, content: '字'.repeat(257)})), /FIXTURE_COMMENT_INVALID/);
    assert.throws(() => normalizeFixture(' '.repeat(65537)), /FIXTURE_TOO_LARGE/);
});
