const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');
const UI = path.resolve('apps/workbench-desktop/ui');

function install(win, hooks) {
  const previous = global.window;
  const oldTs = Module._extensions['.ts'];
  const oldTsx = Module._extensions['.tsx'];
  const oldLoad = Module._load;
  global.window = win;
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  Module._extensions['.tsx'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  const React = require('react');
  Module._load = function (request, parent, isMain) {
    if (request === 'react' && parent && String(parent.filename || '').startsWith(UI)) return Object.assign({}, React, hooks);
    return oldLoad.call(this, request, parent, isMain);
  };
  return function restore() {
    global.window = previous;
    Module._load = oldLoad;
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
    if (oldTsx) Module._extensions['.tsx'] = oldTsx; else delete Module._extensions['.tsx'];
  };
}

function load(win, hooks = {}) {
  const restore = install(win, hooks);
  const file = path.join(UI, 'v561-voice.tsx');
  const source = fs.readFileSync(file, 'utf8').replace("import './v561-voice.css';", '').replace(/^createRoot\(.*$/m, '');
  const m = new Module(file);
  m.filename = file;
  m.paths = Module._nodeModulePaths(path.dirname(file));
  m._compile(ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX, target: ts.ScriptTarget.ES2022 } }).outputText, file);
  return { api: m.exports, restore };
}

function loadSession(win, makeOverrides) {
  const overrides = {};
  let stateIndex = 0;
  const hooks = {
    useState(initial) {
      const index = stateIndex++;
      return [index in overrides ? overrides[index] : initial, () => {}];
    },
    useRef(value) { return { current: value }; },
    useEffect() {},
    useCallback(fn) { return fn; },
  };
  const restore = install(win, hooks);
  const contracts = require(path.resolve('packages/contracts-ts/src/generated/studio/live_session.ts'));
  Object.assign(overrides, makeOverrides(contracts.Event, contracts.Kind));
  const mod = require(path.join(UI, 'night', 'session.tsx'));
  stateIndex = 0;
  const session = mod.useNightSession().session;
  return { session, restore, Event: contracts.Event, Kind: contracts.Kind };
}

test('prepared loop rejects duplicate and post-stop receipts', () => {
  const { api, restore } = load({});
  try {
    const { repeatDecision } = api;
    const completed = { kind: 7, code: 'COMPLETED', requestSequence: '12', contentPrepared: true, visualPrepared: true, ttsPrepared: true, busy: false };
    assert.equal(repeatDecision(11n, completed), 'play');
    assert.equal(repeatDecision(12n, completed), 'wait');
    assert.equal(repeatDecision(null, completed), 'wait');
    assert.equal(repeatDecision(11n, { ...completed, code: 'REPLY_COMPLETED' }), 'play');
    assert.equal(repeatDecision(12n, { ...completed, kind: 6 }), 'stop');
    assert.equal(repeatDecision(11n, { ...completed, contentPrepared: false }), 'stop');
  } finally { restore(); }
});
test('Stop invalidates a pending completion poll without issuing another play', async () => {
  const calls = [];
  let releaseStatus = null;
  const win = { __TAURI__: { core: { invoke(name) {
    calls.push(name);
    if (name === 'v561_live_status') return new Promise(resolve => { releaseStatus = resolve; });
    return Promise.resolve({});
  } } } };
  const text = 'hi';
  const loaded = loadSession(win, (Event, Kind) => ({
    0: Event.create({ version: 1, kind: Kind.KIND_CONTENT_PREPARED, contentPrepared: true, visualPrepared: true, ttsPrepared: true, requestSequence: '2' }),
    4: text,
  }));
  try {
    const s = loaded.session;
    s.playPrepared(text);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(calls.filter(name => name === 'v561_live_play_prepared').length, 1);
    s.applySafetyEnd();
    await new Promise(resolve => setImmediate(resolve));
    assert.ok(calls.includes('v561_live_stop'));
    releaseStatus(Array.from(loaded.Event.encode(loaded.Event.create({ version: 1, kind: 7, code: 'COMPLETED', requestSequence: '3' })).finish()));
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(calls.filter(name => name === 'v561_live_play_prepared').length, 1);
  } finally { loaded.restore(); }
});
test('local generation status and ask eligibility follow the engine view', () => {
  const win = { __TAURI__: { core: { invoke() { throw Error('render must not call models'); } } } };
  for (const [code, expected, ask] of [
    ['PLAYING', '首次声音需要等待数秒', false],
    ['GENERATING_ANSWER', '自动回到被打断的句子', false],
    ['PLAYING_PREPARED', '本次不会调用模型', true],
  ]) {
    const loaded = loadSession(win, (Event, Kind) => ({
      0: Event.create({ version: 1, kind: Kind.KIND_STARTING, busy: true, code, requestSequence: '3', visualPrepared: true, ttsPrepared: true }),
    }));
    try {
      assert.ok(loaded.session.status.includes(expected), code);
      assert.equal(loaded.session.canAsk, ask, code);
      assert.equal(loaded.session.sayState, '本机运行中');
    } finally { loaded.restore(); }
  }
});
test('elapsed uses monotonic difference and reports active local generation', () => {
  const hooks = { useState: value => [value, () => {}], useRef: value => ({ current: value }), useEffect() {} };
  const { api, restore } = load({}, hooks);
  try {
    const element = api.LocalElapsed({ now: () => 10000 });
    assert.equal(element.props['aria-live'], 'off');
    assert.ok(element.props.children.join('').includes('本次已用 0 秒'));
    assert.equal(api.elapsedSeconds(10000, 23999), 13);
    assert.equal(api.elapsedSeconds(10000, 9999), 0);
    assert.equal(api.elapsedSeconds(NaN, 100), 0);
    for (const state of [{ kind: 4, busy: false, code: 'PLAYING' }, { kind: 6, busy: false, code: 'STOPPED' }, { kind: 8, busy: false, code: 'PLAY_FAILED' }])
      assert.equal(api.localGenerationActive(state), false);
    assert.equal(api.localGenerationActive({ kind: 4, busy: true, code: 'PLAYING' }), true);
    assert.equal(api.localGenerationActive({ kind: 4, busy: true, code: 'GENERATING_ANSWER' }), true);
    assert.equal(api.localGenerationActive({ kind: 4, busy: true, code: 'PLAYING_PREPARED' }), false);
  } finally { restore(); }
});

test('repeat loop states how many times it replayed instead of a bare flag', () => {
  const { api, restore } = load({});
  try {
    assert.equal(api.loopStatus(false, 0), '');
    assert.equal(api.loopStatus(false, 7), '');
    assert.equal(api.loopStatus(true, 0), '循环播放已启用。');
    assert.equal(api.loopStatus(true, 1), '循环播放已启用（已重播 1 次）。');
    assert.equal(api.loopStatus(true, 12), '循环播放已启用（已重播 12 次）。');
  } finally { restore(); }
});
