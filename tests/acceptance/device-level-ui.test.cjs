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

test('device level reads only a valid receipt peak/rms pair and stays unavailable otherwise', () => {
  const m = loadLevelModel();
  const unavailable = {available: false, peakQ16: 0, rmsQ16: 0, peakPercent: 0, text: '设备电平不可用'};
  const valid = m.deviceLevel({outputPeakQ16: 32768, outputRmsQ16: 16384});
  assert.equal(valid.available, true);
  assert.equal(valid.peakQ16, 32768);
  assert.equal(valid.rmsQ16, 16384);
  assert.equal(valid.peakPercent, 50);
  assert.equal(valid.text, '设备电平 峰值 -6.0 dBFS · RMS -12.0 dBFS');
  const silent = m.deviceLevel({outputPeakQ16: 0, outputRmsQ16: 0});
  assert.equal(silent.available, true);
  assert.equal(silent.peakPercent, 0);
  assert.equal(silent.text, '设备电平 峰值 -∞ dBFS · RMS -∞ dBFS');
  const full = m.deviceLevel({outputPeakQ16: 65535, outputRmsQ16: 65535});
  assert.equal(full.available, true);
  assert.equal(full.peakPercent, 100);
  assert.equal(full.text, '设备电平 峰值 0.0 dBFS · RMS 0.0 dBFS');
  for (const value of [
    {}, {outputPeakQ16: 32768}, {outputRmsQ16: 16384},
    {outputPeakQ16: 65536, outputRmsQ16: 1}, {outputPeakQ16: -1, outputRmsQ16: 0},
    {outputPeakQ16: 32768, outputRmsQ16: 32769}, {outputPeakQ16: 1.5, outputRmsQ16: 1},
    {outputPeakQ16: '32768', outputRmsQ16: 1}, {outputPeakQ16: null, outputRmsQ16: 1},
    {outputPeakQ16: NaN, outputRmsQ16: 0},
  ]) {
    assert.deepEqual(m.deviceLevel(value), unavailable, JSON.stringify(value));
  }
});

test('live stage renders no synthetic level meter or waveform and binds device samples only', () => {
  const live = fs.readFileSync(path.join(UI, 'night', 'live.tsx'), 'utf8');
  assert.match(live, /import \{ deviceLevel, deviceSamples \} from '\.\/level-model';/);
  assert.match(live, /const samples = deviceSamples\(view\);/);
  assert.match(live, /const level = deviceLevel\(view\);/);
  assert.match(live, /className="levelTag"/);
  assert.match(live, /\{level\.text\}/);
  assert.match(live, /\{level\.available && <span className="levelMeter"/);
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
  assert.match(session, /'live_status'/);
  const css = [path.join(UI, 'workbench.css'), ...fs.readdirSync(path.join(UI, 'night', 'styles')).sort()
    .map(name => path.join(UI, 'night', 'styles', name))].map(file => fs.readFileSync(file, 'utf8')).join('\n');
  for (const selector of ['.levelTag', '.deviceLine', '.sampleTrack', '.levelMeter']) assert.ok(css.includes(selector), selector);
  assert.doesNotMatch(css, /\.levelTag[^}]*animation/);
  assert.doesNotMatch(css, /\.sampleTrack[^}]*animation/);
  assert.doesNotMatch(css, /\.levelMeter[^}]*animation/);
});

test('device level contract flows from output device receipt to live event', () => {
  const read = (...parts) => fs.readFileSync(path.join(...parts), 'utf8');
  const receipt = read('schemas', 'studio', 'stream_audio.proto');
  assert.match(receipt, /optional uint32 output_peak_q16 = 14;/);
  assert.match(receipt, /optional uint32 output_rms_q16 = 15;/);
  const live = read('schemas', 'studio', 'live_session.proto');
  assert.match(live, /optional uint32 output_peak_q16=15;/);
  assert.match(live, /optional uint32 output_rms_q16=16;/);
  const device = read('adapters', 'audio-cpal', 'src', 'stream_device.rs');
  assert.match(device, /struct LevelMeter/);
  assert.match(device, /meter\.observe\(&samples\);/);
  assert.match(device, /pub output_peak_q16: Option<u32>/);
  const keeper = read('apps', 'public-output-keeper', 'src', 'stream_audio_output.rs');
  assert.match(keeper, /output_peak_q16: observation\.output_peak_q16,/);
  assert.match(keeper, /output_rms_q16: observation\.output_rms_q16,/);
  const validation = read('crates', 'nai-contracts', 'src', 'studio_live_validation.rs');
  assert.match(validation, /\(Some\(peak\), Some\(rms\)\) => peak <= 65535 && rms <= peak/);
  const streamAudio = read('apps', 'workbench-engine', 'src', 'audio', 'stream_audio.rs');
  assert.match(streamAudio, /pub\(crate\) fn receipt_level/);
  assert.match(streamAudio, /struct LevelAggregate/);
  const control = read('apps', 'workbench-engine', 'src', 'live', 'control.rs');
  assert.match(control, /r\["output_peak_q16"\]/);
  assert.match(control, /r\["output_rms_q16"\]/);
  const backend = read('apps', 'workbench-desktop', 'src', 'bin', 'workbench.rs');
  assert.doesNotMatch(backend, /fn v561_[a-z_]*level/);
});

test('mid-play progress snapshots drive the live level meter and partial sample count', () => {
  const m = loadLevelModel();
  const progressView = {
    kind: 1, code: 'PLAYING_PREPARED', busy: true,
    samples: '48000', playedSamples: '12000',
    outputPeakQ16: 16384, outputRmsQ16: 8192,
  };
  assert.deepEqual(m.deviceSamples(progressView), {available: true, percent: 25, text: '设备采样 已播 12000 / 48000'});
  const level = m.deviceLevel(progressView);
  assert.equal(level.available, true);
  assert.equal(level.text, '设备电平 峰值 -12.0 dBFS · RMS -18.1 dBFS');
  assert.equal(level.peakPercent, 25);
  const session = fs.readFileSync(path.join('apps', 'workbench-engine', 'src', 'live', 'continuous_session.rs'), 'utf8');
  assert.match(session, /pub type ProgressSink = Arc<dyn Fn\(Progress\) \+ Send \+ Sync>;/);
  assert.match(session, /const PROGRESS_INTERVAL: Duration = Duration::from_millis\(100\);/);
  assert.match(session, /struct ProgressPump/);
  assert.match(session, /pub fn start_with_progress/);
  assert.match(session, /sink\(progress\);/);
  assert.match(session, /profile_live_progress_during_real_device_playback/);
  const output = fs.readFileSync(path.join('apps', 'workbench-engine', 'src', 'live', 'stream_output.rs'), 'utf8');
  assert.match(output, /pub fn set_progress/);
  assert.match(output, /fn progress_callback/);
  const script = fs.readFileSync(path.join('apps', 'workbench-engine', 'src', 'speech', 'stream_script.rs'), 'utf8');
  assert.match(script, /Session::start_with_progress\(/);
  assert.match(script, /session\.progress_callback\(\)/);
  const plan = fs.readFileSync(path.join('apps', 'workbench-engine', 'src', 'speech', 'prepared_plan.rs'), 'utf8');
  assert.match(plan, /session\.progress_callback\(\)/);
  const control = fs.readFileSync(path.join('apps', 'workbench-engine', 'src', 'live', 'control.rs'), 'utf8');
  assert.match(control, /fn progress_sink/);
  assert.match(control, /set_progress\(Some\(progress_sink\(/);
  assert.match(control, /output_peak_q16: progress\.output_peak_q16/);
  assert.equal((control.match(/set_progress\(None\)/g) || []).length, 3);
  assert.match(control, /move \|\| prepared_code/);
  assert.match(control, /"PLAYING_PREPARED"/);
});

test('walkthrough asserts the unavailable level state and keeps a closed command surface', () => {
  const pages = fs.readFileSync(path.join('scripts', 'check-workbench-pages.mjs'), 'utf8');
  assert.match(pages, /document\.querySelectorAll\('\.meter, \.waves'\)\.length/);
  assert.match(pages, /fake level elements/);
  assert.match(pages, /device level unavailable note missing/);
  assert.match(pages, /device sample track/);
  assert.match(pages, /device sample readout/);
  const backend = fs.readFileSync(path.join('apps', 'workbench-desktop', 'src', 'bin', 'workbench.rs'), 'utf8');
  assert.doesNotMatch(backend, /fn v561_[a-z_]*level/);
});
