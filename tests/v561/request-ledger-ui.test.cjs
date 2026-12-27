const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');
const BIN = path.resolve('apps/workbench-desktop/src/bin');

function loadLedgerModel() {
  const oldTs = Module._extensions['.ts'];
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', 'ledger-model.ts'));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
  }
}

const calls = { total: 2, completed: 1, failed: 1, known_cost_count: 1, known_cost_micros: 1200, unknown_cost_count: 1 };

test('ledger formats stages, terminal states, samples, calls and session from trace data', () => {
  const m = loadLedgerModel();
  assert.equal(m.stageChain(['received', 'decided', 'permitted', 'sampled', 'returned']), '收件 → 决策 → 许可 → 设备采样 → 归位');
  assert.equal(m.stageChain([]), '无阶段记录');
  assert.equal(m.stageLabel('mystery'), 'mystery');
  assert.equal(m.stageLabel(''), '未知阶段');

  assert.equal(m.terminalText({ kind: 'returned', layer: 'local' }), '已归位（本机）');
  assert.equal(m.terminalText({ kind: 'failed', at: 'permitted', layer: 'obs' }), '失败于许可（OBS）');
  assert.equal(m.terminalText({ kind: 'pending', last_stage: 'sampled' }), '未完成，停留在设备采样');
  assert.equal(m.terminalText({ kind: 'returned' }), '已归位（未知层）');
  assert.equal(m.terminalText({ kind: 'weird' }), '状态未知');
  assert.equal(m.terminalTone({ kind: 'returned', layer: 'local' }), 'green');
  assert.equal(m.terminalTone({ kind: 'failed', at: 'received', layer: 'local' }), 'amber');
  assert.equal(m.terminalTone({ kind: 'pending', last_stage: 'received' }), '');

  assert.equal(m.samplesText(0), '0 个');
  assert.equal(m.samplesText(5), '5 个');
  assert.equal(m.samplesText(null), '未记录');
  assert.equal(m.samplesText(undefined), '未记录');

  assert.equal(m.callsText(calls), '调用 2（完成 1 / 失败 1）');
  assert.equal(m.sessionText({ session: { session_id: 's1', policy_version: 3, started_at_ms: 1, terminated_reason: null }, event_count: 2, request_ids: [], termination_reason: null }),
    's1 · 策略版本 3 · 进行中');
  assert.equal(m.sessionText({ session: { session_id: 's1', policy_version: 1, started_at_ms: 1, terminated_reason: 'operator-stop' }, event_count: 2, request_ids: [], termination_reason: 'operator-stop' }),
    's1 · 策略版本 1 · operator-stop');
  assert.equal(m.sessionText({ session: null, event_count: 0, request_ids: [], termination_reason: null }), '');
});

test('runs page embeds the request ledger and the ledger only reads the existing evidence contract', () => {
  const ops = fs.readFileSync(path.join(UI, 'night', 'pages-ops.tsx'), 'utf8');
  const ledger = fs.readFileSync(path.join(UI, 'night', 'ledger.tsx'), 'utf8');
  const core = fs.readFileSync(path.join(UI, 'night', 'core.tsx'), 'utf8');
  const rust = fs.readFileSync(path.join(BIN, 'v561_voice_workbench.rs'), 'utf8');

  assert.match(ops, /import \{ RequestLedger \} from '\.\/ledger';/);
  const runs = ops.slice(ops.indexOf('export function RunsPage'), ops.indexOf("const PLATFORM_NOTE"));
  assert.match(runs, /<RequestLedger \/>/);
  assert.match(runs, /className="cols"/);

  const commands = [...ledger.matchAll(/invoke<[^>]+>\('([^']+)'/g)].map(m => m[1]);
  assert.deepEqual([...new Set(commands)], ['v561_session_evidence']);
  const actions = [...ledger.matchAll(/action: '([^']+)'/g)].map(m => m[1]);
  assert.deepEqual([...new Set(actions)], ['status', 'trace']);
  assert.match(ledger, /trace,/);
  assert.match(ledger, /request_id: requestId/);

  // The evidence command is already registered in the native host; the ledger
  // must not introduce a new backend command.
  assert.match(rust, /fn v561_session_evidence\(/);
  assert.match(rust, /EvidenceRequest::Trace \{ request_id \}/);

  for (const code of ['EVIDENCE_NO_SESSION', 'EVIDENCE_SESSION_ENDED', 'EVIDENCE_UNKNOWN_REQUEST', 'EVIDENCE_REQUEST_INVALID']) {
    assert.match(core, new RegExp(`errors\\.${code} = '[^']+'`));
  }
});
