const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');

function loadLevelModel() {
  const oldTs = Module._extensions['.ts'];
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', 'level-model.ts'));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
  }
}

test('device sample readout follows device-confirmed played and total samples', () => {
  const m = loadLevelModel();
  assert.equal(m.LEVEL_UNAVAILABLE, '设备电平不可用');
  assert.equal(m.SAMPLES_UNAVAILABLE, '设备采样未回报');
  const partial = m.deviceSamples({samples: '48000', playedSamples: '12000'});
  assert.deepEqual(partial, {available: true, percent: 25, text: '设备采样 已播 12000 / 48000'});
  const complete = m.deviceSamples({samples: 480, playedSamples: 480});
  assert.deepEqual(complete, {available: true, percent: 100, text: '设备采样 已播 480 / 480'});
  const third = m.deviceSamples({samples: '3', playedSamples: '1'});
  assert.equal(third.available, true);
  assert.equal(third.percent, 33.3);
  assert.equal(third.text, '设备采样 已播 1 / 3');
});

test('missing or invalid device samples show unavailable instead of a number', () => {
  const m = loadLevelModel();
  const unavailable = {available: false, percent: 0, text: '设备采样未回报'};
  for (const value of [
    {}, {samples: '480'}, {playedSamples: '1'}, {samples: '0', playedSamples: '0'},
    {samples: '480', playedSamples: '481'}, {samples: '480', playedSamples: '-1'},
    {samples: 'abc', playedSamples: '1'}, {samples: '', playedSamples: '1'},
    {samples: 1.5, playedSamples: 1}, {samples: null, playedSamples: '1'},
  ]) {
    assert.deepEqual(m.deviceSamples(value), unavailable, JSON.stringify(value));
  }
});

test('live stage renders no synthetic level meter or waveform and binds device samples only', () => {
  const live = fs.readFileSync(path.join(UI, 'night', 'live.tsx'), 'utf8');
  assert.match(live, /import \{ LEVEL_UNAVAILABLE, deviceSamples \} from '\.\/level-model';/);
  assert.match(live, /const samples = deviceSamples\(view\);/);
  assert.match(live, /className="levelTag"/);
  assert.match(live, /className="sampleTrack"/);
  assert.match(live, /className="device-samples"/);
  assert.match(live, /className="deviceLine" role="status"/);
  assert.doesNotMatch(live, /\bMeter\b/);
  assert.doesNotMatch(live, /\bBARS\b/);
  assert.doesNotMatch(live, /className="meter"/);
  assert.doesNotMatch(live, /className="waves/);
  assert.doesNotMatch(live, /0\.35/);
  const model = fs.readFileSync(path.join(UI, 'night', 'level-model.ts'), 'utf8');
  assert.doesNotMatch(model, /from 'react'|__TAURI__|invoke\(/);
  const session = fs.readFileSync(path.join(UI, 'night', 'session.tsx'), 'utf8');
  assert.match(session, /'v561_live_status'/);
  const css = fs.readFileSync(path.join(UI, 'v561-voice.css'), 'utf8');
  for (const selector of ['.levelTag', '.deviceLine', '.sampleTrack']) assert.ok(css.includes(selector), selector);
  assert.doesNotMatch(css, /\.levelTag[^}]*animation/);
  assert.doesNotMatch(css, /\.sampleTrack[^}]*animation/);
});

test('walkthrough asserts the unavailable level state and keeps a closed command surface', () => {
  const pages = fs.readFileSync(path.join('scripts', 'check-v561-pages.mjs'), 'utf8');
  assert.match(pages, /document\.querySelectorAll\('\.meter, \.waves'\)\.length/);
  assert.match(pages, /fake level elements/);
  assert.match(pages, /device level unavailable note missing/);
  assert.match(pages, /device sample track/);
  assert.match(pages, /device sample readout/);
  const backend = fs.readFileSync(path.join('apps', 'workbench-desktop', 'src', 'bin', 'v561_voice_workbench.rs'), 'utf8');
  assert.doesNotMatch(backend, /fn v561_[a-z_]*level/);
});
