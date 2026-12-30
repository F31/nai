// Pure operator-panel helpers: numeric guards, readable labels and summaries.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const root = path.resolve(__dirname, '../..');
const source = fs.readFileSync(path.join(root, 'apps/workbench-desktop/ui/night/operator-model.ts'), 'utf8');
const js = ts.transpileModule(source, {compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022}}).outputText;
const compiled = {exports: {}};
new Function('module', 'exports', js)(compiled, compiled.exports);
const {
    MEMORY_DOMAIN_LABELS, MEMORY_SCOPE_LABELS, EVIDENCE_LAYER_LABELS, EVIDENCE_STAGE_LABELS,
    parseOptionalInt, parseRequiredInt, summarizeMemoryEntries, formatEvidenceLayers,
} = compiled.exports;

test('optional integer parsing rejects NaN and unsafe integers without inventing values', () => {
    assert.deepEqual(parseOptionalInt('  '), {ok: true, value: null});
    assert.deepEqual(parseOptionalInt('4800'), {ok: true, value: 4800});
    assert.deepEqual(parseOptionalInt('-1'), {ok: true, value: -1});
    assert.equal(parseOptionalInt('1e3').ok, false);
    assert.equal(parseOptionalInt('12.5').ok, false);
    assert.equal(parseOptionalInt('Infinity').ok, false);
    assert.equal(parseOptionalInt('99999999999999999999').ok, false);
    assert.deepEqual(parseRequiredInt('', '策略版本'), {ok: false, error: '策略版本不能为空。'});
    assert.deepEqual(parseRequiredInt('abc', '策略版本'), {ok: false, error: '策略版本：请填写整数（或留空）。'});
    assert.deepEqual(parseRequiredInt('3', '策略版本'), {ok: true, value: 3});
});

test('operator labels cover every domain, scope, layer and stage used by the panels', () => {
    for (const domain of ['work', 'session', 'audience', 'program', 'story', 'operations', 'persona']) {
        assert.ok(MEMORY_DOMAIN_LABELS[domain], `missing domain label: ${domain}`);
    }
    for (const scope of ['decision', 'summary', 'prefetch', 'playback']) {
        assert.ok(MEMORY_SCOPE_LABELS[scope], `missing scope label: ${scope}`);
    }
    for (const layer of ['simulated', 'local', 'obs', 'platform', 'audience']) {
        assert.ok(EVIDENCE_LAYER_LABELS[layer], `missing layer label: ${layer}`);
    }
    for (const stage of ['received', 'decided', 'permitted', 'sampled', 'returned', 'failed']) {
        assert.ok(EVIDENCE_STAGE_LABELS[stage], `missing stage label: ${stage}`);
    }
});

test('memory entries summarize domain, identity, expiry and content without raw JSON', () => {
    assert.deepEqual(summarizeMemoryEntries([]), ['当前没有记忆条目。']);
    const lines = summarizeMemoryEntries([{
        key: 'k1', domain: 'audience', subject: {platform: 'douyin', room: 'r1', uid: 'u1'},
        logical_key: 'gift.preference', source: 'operator:ui', version: 2, expires_at_ms: null,
        usable_scope: 'decision', content: '偏好鲜花',
    }], 8);
    assert.equal(lines.length, 1);
    assert.match(lines[0], /观众 · gift\.preference · v2 · 判定 · douyin\/r1\/u1 · 不过期 · 偏好鲜花/);
    const truncated = summarizeMemoryEntries(Array.from({length: 10}, (_, i) => ({
        key: 'k' + i, domain: 'work', subject: {platform: '', room: '', uid: ''},
        logical_key: 'item-' + i, source: 'operator:ui', version: 1, expires_at_ms: 1,
        usable_scope: 'summary', content: 'c',
    })), 3);
    assert.equal(truncated.length, 4);
    assert.match(truncated[3], /另有 7 条/);
});

test('evidence layers render Chinese names plus raw layer identifiers', () => {
    const rows = formatEvidenceLayers([
        {layer: 'local', received: 5, returned: 4, failed: 1, certified: true},
        {layer: 'platform', received: 2, returned: 0, failed: 0, certified: false},
    ]);
    assert.equal(rows.length, 2);
    assert.match(rows[0], /本机（local）：收件 5 · 归位 4 · 失败 1 · 已确认/);
    assert.match(rows[1], /平台（platform）：收件 2 · 归位 0 · 失败 0 · 未确认/);
});
