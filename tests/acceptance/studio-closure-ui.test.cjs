const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');

function loadNight(name) {
  const oldTs = Module._extensions['.ts'];
  const compile = (m, f) => m._compile(
    ts.transpileModule(fs.readFileSync(f, 'utf8'), {
      compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022},
    }).outputText,
    f,
  );
  Module._extensions['.ts'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', name));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
  }
}

function library(overrides = {}) {
  return {
    config: {selection: 'random_without_replacement', on_exhaustion: 'rotate', default_weight: 1},
    references: [{path: 'D:/stories', authorized_until_ms: null, status: null, files: 2}],
    entries: 2,
    round: 1,
    used_in_round: 0,
    remaining_in_round: 2,
    history: 0,
    checkpoint: null,
    ...overrides,
  };
}

test('datetime-local values parse and format in local time', () => {
  const m = loadNight('studio-model.ts');
  const ms = new Date(2026, 11, 28, 18, 30, 0).getTime();
  assert.equal(m.datetimeLocalToMs('2026-12-28T18:30'), ms);
  assert.equal(m.msToDatetimeLocal(ms), '2026-12-28T18:30');
  assert.equal(m.datetimeLocalToMs(m.msToDatetimeLocal(ms)), ms);
  assert.equal(m.datetimeLocalToMs('2026-12-28T18:30:45'), new Date(2026, 11, 28, 18, 30, 45).getTime());
  assert.equal(m.datetimeLocalToMs(''), null);
  assert.equal(m.datetimeLocalToMs('not-a-date'), null);
  assert.equal(m.datetimeLocalToMs('2026-02-30T10:00'), null);
  assert.equal(m.datetimeLocalToMs('2026-13-01T10:00'), null);
  assert.equal(m.datetimeLocalToMs('2026-12-28T24:00'), null);
  assert.equal(m.formatDateTime(null), '—');
  assert.equal(m.formatDateTime(undefined), '—');
  assert.equal(m.formatDateTime(ms), '2026-12-28 18:30:00');
});

test('library begin button explains every blocking condition', () => {
  const m = loadNight('studio-model.ts');
  const busy = m.libraryBeginState(library(), true);
  assert.equal(busy.disabled, true);
  assert.match(busy.reason, /本场运行中/);
  assert.equal(busy.toLibrary, false);

  assert.deepEqual(m.libraryBeginState(null, false), {disabled: false, reason: '', toLibrary: false});
  assert.deepEqual(m.libraryBeginState(library(), false), {disabled: false, reason: '', toLibrary: false});

  const unknown = m.libraryBeginState(library({checkpoint: {content_id: 'c', round: 1, sentence_index: 0, pending: false, unknown: true}}), false);
  assert.equal(unknown.disabled, true);
  assert.match(unknown.reason, /播放位置未知/);
  assert.equal(unknown.toLibrary, true);

  const bad = m.libraryBeginState(library({references: [
    {path: 'D:/a', authorized_until_ms: null, status: 'NARRATIVE_REFERENCE_UNAVAILABLE', files: 0},
    {path: 'D:/b', authorized_until_ms: null, status: null, files: 2},
  ]}), false);
  assert.equal(bad.disabled, true);
  assert.match(bad.reason, /有 1 个授权目录失效或已过期/);
  assert.equal(bad.toLibrary, true);

  const noRefs = m.libraryBeginState(library({references: [], entries: 0, remaining_in_round: 0}), false);
  assert.equal(noRefs.disabled, true);
  assert.match(noRefs.reason, /尚未授权内容目录/);

  const empty = m.libraryBeginState(library({entries: 0, remaining_in_round: 0}), false);
  assert.equal(empty.disabled, true);
  assert.match(empty.reason, /没有可讲内容/);
});

test('library next-step guidance covers unknown, cleared and re-authorize states', () => {
  const m = loadNight('studio-model.ts');
  assert.equal(m.libraryNextStep(null, false), null);
  assert.equal(m.libraryNextStep(library(), false), null);

  const unknown = m.libraryNextStep(library({checkpoint: {content_id: 'c', round: 1, sentence_index: 0, pending: false, unknown: true}}), false);
  assert.equal(unknown.kind, 'clear');
  assert.match(unknown.text, /清除未知位置/);

  const clearedEmpty = m.libraryNextStep(library({references: [], entries: 0, remaining_in_round: 0}), true);
  assert.equal(clearedEmpty.kind, 'reauthorize');
  assert.match(clearedEmpty.text, /重新添加授权目录/);
  assert.match(clearedEmpty.text, /复检并重建索引/);

  const clearedReady = m.libraryNextStep(library(), true);
  assert.equal(clearedReady.kind, 'ready');
  assert.match(clearedReady.text, /授权目录仍有可用条目/);

  const noRefs = m.libraryNextStep(library({references: [], entries: 0}), false);
  assert.equal(noRefs.kind, 'reauthorize');
  assert.match(noRefs.text, /尚未授权内容目录/);
});

test('story gates require a valid vote window, identity and matching failure class', () => {
  const m = loadNight('studio-model.ts');
  const now = 1_000_000;
  const identity = {platform: 'douyin', room: 'r1', uid: 'u1'};
  const base = {active_branch: 'b-1-1', vote_round: 1, vote_closes_at_ms: null, last_failure: null, prefetch: null};

  const none = m.storyGates(null, now, null, identity);
  assert.equal(none.beginVote.disabled, true);
  assert.equal(none.resolveVote.disabled, true);
  assert.equal(none.castVote.disabled, true);
  assert.equal(none.quotaFallback.disabled, true);
  assert.equal(none.generationFallback.disabled, true);
  assert.equal(none.voteOpen, false);

  const ready = m.storyGates(base, now, now + 60_000, identity);
  assert.equal(ready.beginVote.disabled, false);
  assert.equal(ready.resolveVote.disabled, true);
  assert.equal(ready.resolveVote.reason, '当前没有进行中的投票轮。');
  assert.equal(ready.castVote.disabled, true);
  assert.equal(ready.castVote.reason, '请先开启投票轮。');

  assert.equal(m.storyGates(base, now, null, identity).beginVote.disabled, true);
  assert.match(m.storyGates(base, now, now, identity).beginVote.reason, /晚于当前时间/);

  const open = {...base, vote_closes_at_ms: now + 1500};
  const openGates = m.storyGates(open, now, now + 60_000, identity);
  assert.equal(openGates.voteOpen, true);
  assert.equal(openGates.voteEnded, false);
  assert.equal(openGates.voteRemainingSec, 2);
  assert.equal(openGates.resolveVote.disabled, true);
  assert.match(openGates.resolveVote.reason, /剩余 2 秒/);
  assert.equal(openGates.castVote.disabled, false);
  const noIdentity = m.storyGates(open, now, now + 60_000, {platform: 'douyin', room: ' ', uid: ''});
  assert.equal(noIdentity.castVote.disabled, true);
  assert.match(noIdentity.castVote.reason, /可靠 UID/);

  const closed = m.storyGates(open, now + 1500, now + 60_000, identity);
  assert.equal(closed.voteEnded, true);
  assert.equal(closed.voteRemainingSec, 0);
  assert.equal(closed.resolveVote.disabled, false);
  assert.equal(closed.castVote.disabled, true);
  assert.match(closed.castVote.reason, /已截止/);

  const quota = m.storyGates({...base, last_failure: 'STORY_QUOTA_EXHAUSTED'}, now, now + 60_000, identity);
  assert.equal(quota.quotaFallback.disabled, false);
  assert.equal(quota.generationFallback.disabled, true);
  const generation = m.storyGates({...base, last_failure: 'STORY_GENERATION_FAILED'}, now, now + 60_000, identity);
  assert.equal(generation.quotaFallback.disabled, true);
  assert.equal(generation.generationFallback.disabled, false);
  const other = m.storyGates({...base, last_failure: 'STORY_OUTLINE_INVALID'}, now, now + 60_000, identity);
  assert.equal(other.quotaFallback.disabled, true);
  assert.equal(other.generationFallback.disabled, true);
});

test('pending human exception countdown floors at zero', () => {
  const m = loadNight('studio-model.ts');
  assert.equal(m.pendingExceptionRemaining(null, 1000), null);
  assert.equal(m.pendingExceptionRemaining(undefined, 1000), null);
  assert.equal(m.pendingExceptionRemaining(2200, 1000), 2);
  assert.equal(m.pendingExceptionRemaining(1000, 1000), 0);
  assert.equal(m.pendingExceptionRemaining(500, 1000), 0);
});

test('skill deep links carry the target tab', () => {
  const m = loadNight('skills-model.ts');
  assert.equal(m.SKILL_META.unattended.page, 3);
  assert.equal(m.SKILL_META.unattended.tab, 'safety');
  for (const key of ['qa', 'interact', 'library', 'story', 'memory', 'evidence']) {
    assert.equal(m.SKILL_META[key].tab, undefined, key + ' should open its page without a tab');
  }
});
