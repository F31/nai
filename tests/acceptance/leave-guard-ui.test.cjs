const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');

function loadDraft() {
  const oldTs = Module._extensions['.ts'];
  const oldTsx = Module._extensions['.tsx'];
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  Module._extensions['.tsx'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', 'draft.ts'));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
    if (oldTsx) Module._extensions['.tsx'] = oldTsx; else delete Module._extensions['.tsx'];
  }
}

test('draft hub lists only dirty guards and unregisters on leave', () => {
  const { createDraftHub } = loadDraft();
  const hub = createDraftHub();
  let dirty = false;
  const removeA = hub.register({ label: '语音模型配置', dirty: () => dirty, save: async () => ({ ok: true }) });
  hub.register({ label: '无关面板', dirty: false, save: async () => ({ ok: true }) });
  assert.equal(hub.size(), 2);
  assert.deepEqual(hub.pending(), []);
  dirty = true;
  assert.deepEqual(hub.pending().map(guard => guard.label), ['语音模型配置']);
  removeA();
  assert.equal(hub.size(), 1);
  assert.deepEqual(hub.pending(), []);
  hub.clear();
  assert.equal(hub.size(), 0);
});

test('savePending saves in order and never continues after a failure or throw', async () => {
  const { savePending } = loadDraft();
  const order = [];
  const ok = await savePending([
    { label: '甲', dirty: true, save: async () => { order.push('甲'); return { ok: true }; } },
    { label: '乙', dirty: true, save: async () => { order.push('乙'); return { ok: true }; } },
  ]);
  assert.deepEqual(order, ['甲', '乙']);
  assert.equal(ok.ok, true);

  const blocked = [];
  const failed = await savePending([
    { label: '语音模型配置', dirty: true, save: async () => ({ ok: false, error: '请完整填写语音服务配置。' }) },
    { label: '不应执行', dirty: true, save: async () => { blocked.push('x'); return { ok: true }; } },
  ]);
  assert.equal(failed.ok, false);
  assert.equal(failed.error, '请完整填写语音服务配置。');
  assert.deepEqual(blocked, []);

  const thrown = await savePending([
    { label: '互动致谢策略', dirty: true, save: async () => { throw new Error('IPC_DOWN'); } },
  ]);
  assert.equal(thrown.ok, false);
  assert.match(thrown.error, /互动致谢策略保存失败，尚未离开/);

  const fallback = await savePending([
    { label: '已确认 FAQ 草稿', dirty: true, save: async () => ({ ok: false }) },
  ]);
  assert.equal(fallback.ok, false);
  assert.match(fallback.error, /已确认 FAQ 草稿保存失败，尚未离开/);
});

test('useDraftGuard registers live dirty state and removes it on unmount', async () => {
  const hub = loadDraft().createDraftHub();
  const previous = global.window;
  const oldTs = Module._extensions['.ts'];
  const oldTsx = Module._extensions['.tsx'];
  const oldLoad = Module._load;
  global.window = {};
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  Module._extensions['.tsx'] = compile;
  let cleanup = null;
  const state = {dirty: false};
  const latestSave = async () => ({ ok: true });
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  const React = require('react');
  Module._load = function (request, parent, isMain) {
    if (request === 'react' && parent && String(parent.filename || '').startsWith(UI)) {
      return Object.assign({}, React, {
        useContext: () => hub,
        useRef: value => ({ current: value }),
        useEffect: fn => { cleanup = fn(); },
      });
    }
    return oldLoad.call(this, request, parent, isMain);
  };
  try {
    const { useDraftGuard } = require(path.join(UI, 'night', 'guard.tsx'));
    useDraftGuard('语音模型配置', () => state.dirty, latestSave);
    assert.equal(hub.size(), 1);
    assert.deepEqual(hub.pending(), []);
    state.dirty = true;
    assert.deepEqual(hub.pending().map(guard => guard.label), ['语音模型配置']);
    cleanup();
    assert.equal(hub.size(), 0);
    // A second hook instance stays independent and updates its own latest save.
    let saved = 0;
    const removeDirty = hub.register({ label: 'LLM 文本模型配置', dirty: true, save: async () => { saved += 1; return { ok: true }; } });
    assert.deepEqual(hub.pending().map(guard => guard.label), ['LLM 文本模型配置']);
    const result = await loadDraft().savePending(hub.pending());
    assert.equal(result.ok, true);
    assert.equal(saved, 1);
    removeDirty();
  } finally {
    global.window = previous;
    Module._load = oldLoad;
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
    if (oldTsx) Module._extensions['.tsx'] = oldTsx; else delete Module._extensions['.tsx'];
  }
});
