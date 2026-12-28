const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');

function loadTrialModel() {
  const oldTs = Module._extensions['.ts'];
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', 'policy-trial-model.ts'));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
  }
}

test('snapshot carries applied conversation and gift revisions with safe defaults', () => {
  const m = loadTrialModel();
  const fresh = m.buildSnapshot({}, {}, {});
  assert.deepEqual(fresh.revisions, {conversation: 0, gift: 0});
  const active = m.buildSnapshot({conversation_revision: 3, gift_revision: 2}, {}, {});
  assert.deepEqual(active.revisions, {conversation: 3, gift: 2});
  const bad = m.buildSnapshot({conversation_revision: '5', gift_revision: -1}, {}, {});
  assert.deepEqual(bad.revisions, {conversation: 0, gift: 0});
  const fractional = m.buildSnapshot({conversation_revision: 1.5, gift_revision: null}, {}, {});
  assert.deepEqual(fractional.revisions, {conversation: 0, gift: 0});
});

test('both policy saves send the revision they were drafted against', () => {
  const panels = fs.readdirSync(path.join(UI, 'night'))
    .filter(name => /^panels-.*\.tsx$/.test(name))
    .sort()
    .map(name => fs.readFileSync(path.join(UI, 'night', name), 'utf8'))
    .join('\n');
  assert.match(panels, /action: saveFlag \? 'configure_conversation' : 'status',[\s\S]{0,220}expectedRevision: saveFlag \? revision : undefined/);
  assert.match(panels, /action: saveFlag \? 'configure_gifts' : 'status',[\s\S]{0,320}expectedRevision: saveFlag \? revision : undefined/);
  assert.match(panels, /action: 'configure_conversation',[\s\S]{0,220}expectedRevision: revision/);
  assert.equal((panels.match(/expectedRevision/g) || []).length, 3);
  assert.match(panels, /conversation_revision\?: number/);
  assert.match(panels, /gift_revision\?: number/);
});

test('stale revision is reported and reloads the applied baseline without discarding the draft', () => {
  const panels = fs.readdirSync(path.join(UI, 'night'))
    .filter(name => /^panels-.*\.tsx$/.test(name))
    .sort()
    .map(name => fs.readFileSync(path.join(UI, 'night', name), 'utf8'))
    .join('\n');
  assert.equal((panels.match(/String\(error\) === 'POLICY_REVISION_STALE'/g) || []).length, 3);
  assert.match(panels, /setBaseline\(latest\.conversation_preferences\)/);
  assert.match(panels, /setBaseline\(\{policy: latest\.gift_policy, labels: latestLabels\}\)/);
  // The stale branches only reload baseline + revision; the editable draft state stays untouched.
  assert.match(panels, /if \(saveFlag && String\(error\) === 'POLICY_REVISION_STALE'\) \{[\s\S]{0,700}setBaseline\(latest\.conversation_preferences\)/);
  assert.match(panels, /if \(saveFlag && String\(error\) === 'POLICY_REVISION_STALE'\) \{[\s\S]{0,800}setBaseline\(\{policy: latest\.gift_policy/);
  assert.equal((panels.match(/setPrefs\(latest/g) || []).length, 0);
  assert.equal((panels.match(/setPolicy\(latest/g) || []).length, 0);
  const api = fs.readFileSync(path.join(UI, 'night', 'api.ts'), 'utf8');
  assert.match(api, /errors\.POLICY_REVISION_STALE = '策略已被更新，本次保存基于旧修订，未覆盖新值；已载入最新已应用策略，请核对差异后重新保存。'/);
  assert.match(api, /errors\.POLICY_REVISION_REQUIRED = /);
  assert.match(api, /errors\.POLICY_REVISION_IO = /);
});

test('policy forms show the applied revision and the effect point', () => {
  const panels = fs.readdirSync(path.join(UI, 'night'))
    .filter(name => /^panels-.*\.tsx$/.test(name))
    .sort()
    .map(name => fs.readFileSync(path.join(UI, 'night', name), 'utf8'))
    .join('\n');
  assert.equal((panels.match(/待应用修改 \{changes\.length\} 项（修订 \{revision\} → \{revision \+ 1\}；保存后立即替换本场已应用设置）：/g) || []).length, 2);
  assert.equal((panels.match(/当前已应用修订 \{revision\}；保存后立即应用为修订 \{revision \+ 1\}/g) || []).length, 2);
  assert.match(panels, /生效点：下一次回复判定起（不中断当前在途播放）。撤权、静音与停止立即生效。/);
  assert.match(panels, /语音互动会话中修改默认模式自下一次回复判定起生效，已判定候选与在途播报保持不变；音画自动回复沿用混合路由。/);
  assert.match(panels, /生效点：下一次致谢判定起（不中断当前在途播放）。/);
  const trial = fs.readFileSync(path.join(UI, 'night', 'policy-trial.tsx'), 'utf8');
  assert.match(trial, /互动修订 \{snapshot\.revisions\.conversation\}、致谢修订 \{snapshot\.revisions\.gift\}/);
});
