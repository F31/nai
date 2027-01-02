const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');

function loadNightModule(file) {
  const oldTs = Module._extensions['.ts'];
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', file));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
  }
}

test('task routing summary aggregates only existing default model configurations', () => {
  const m = loadNightModule('task-routing-model.ts');
  assert.equal(m.TASK_ROUTING_UNAVAILABLE, '按用途路由尚未接入：没有按用途选择模型的开关或字段，当前所有任务固定使用各模型的默认配置。');

  const empty = m.buildTaskRouting({tts: null, llm: null, visual: null});
  assert.deepEqual(empty.rows.map(row => [row.key, row.label, row.value, row.tab]), [
    ['llm', '回复与策略判定', '默认文本模型：尚未读取', 'llm'],
    ['tts', '语音合成', '默认语音配置：尚未读取', 'tts'],
    ['video', '数字人画面', '本场肖像：尚未读取 · FlashHead 目录：未识别', 'video'],
  ]);
  assert.equal(empty.summary, '已汇总 3 项默认配置 · 按用途路由尚未接入');
  assert.equal(empty.unavailable, m.TASK_ROUTING_UNAVAILABLE);

  const configured = m.buildTaskRouting({
    llm: {active: '主模型', models: {'主模型': {base_url: 'https://example.invalid/v1', model: 'deepseek-chat'}, '备用': {model: 'qwen'}}},
    tts: {active: '默认语音', models: {'默认语音': {endpoint: 'http://127.0.0.1:8000/v1', provider: {qwen: {model: 'qwen3-tts-1.7b-customvoice', voice: 'vivian'}}}}},
    visual: {model_dir: 'D:/FlashHead', selected: 'p1', portraits: [{id: 'p1', name: '小晴'}]},
    visualPrepared: true,
  });
  const byKey = Object.fromEntries(configured.rows.map(row => [row.key, row]));
  assert.equal(byKey.llm.value, '默认文本模型：主模型（deepseek-chat）');
  assert.match(byKey.llm.note, /固定使用「LLM 文本模型」页签的默认模型/);
  assert.equal(byKey.tts.value, '默认语音配置：默认语音 · Qwen3-TTS · qwen3-tts-1.7b-customvoice · 音色 vivian');
  assert.equal(byKey.video.value, '本场肖像：小晴 · FlashHead 目录：D:/FlashHead');
  assert.match(byKey.video.note, /画面准备：已准备/);

  const audiocpp = m.buildTaskRouting({
    llm: {active: '唯一模型', models: {}},
    tts: {active: '本机', models: {'本机': {provider: {audiocpp: {model: 'cosyvoice3', voice: ''}}}}},
    visual: {model_dir: null, selected: null, portraits: []},
    visualPrepared: false,
  });
  const rows = Object.fromEntries(audiocpp.rows.map(row => [row.key, row]));
  assert.equal(rows.llm.value, '默认文本模型：唯一模型');
  assert.equal(rows.tts.value, '默认语音配置：本机 · audiocpp · cosyvoice3 · 音色由服务端默认');
  assert.equal(rows.video.value, '本场肖像：未选择 · FlashHead 目录：未识别');
  assert.match(rows.video.note, /画面准备：未准备/);

  const unsaved = m.buildTaskRouting({
    llm: {active: null, models: {}},
    tts: {active: null, models: {}},
    visual: {model_dir: 'D:/FlashHead', selected: 'p9', portraits: [], blocker: 'MEMORY_EXHAUSTED'},
  });
  const plain = Object.fromEntries(unsaved.rows.map(row => [row.key, row]));
  assert.equal(plain.llm.value, '默认文本模型：未保存（使用本机配置默认）');
  assert.equal(plain.tts.value, '默认语音配置：随本机音画设置');
  assert.equal(plain.video.value, '数字人画面：资源不足已阻断');

  const noProvider = m.buildTaskRouting({llm: null, tts: {active: '空配置', models: {'空配置': {provider: null}}}, visual: null});
  assert.equal(noProvider.rows[1].value, '默认语音配置：空配置（未保存服务类型）');
});

test('system settings advertises only the shortcut that the shell actually binds', () => {
  const m = loadNightModule('settings-model.ts');
  assert.equal(m.SHORTCUT_ROWS.length, 1);
  const shortcut = m.SHORTCUT_ROWS[0];
  assert.equal(shortcut.keys, 'Alt+M');
  assert.match(shortcut.title, /立即静音/);
  assert.match(shortcut.detail, /弹窗打开时均生效/);
  assert.match(shortcut.detail, /静音后须结束本场并重新开播才恢复输出/);
  assert.match(shortcut.detail, /未收到静音回执，状态未知/);
  assert.match(m.SHORTCUT_NOTE, /当前仅此一项键盘快捷键/);
  assert.match(m.SHORTCUT_NOTE, /不提供自定义或改键/);

  const session = fs.readFileSync(path.join(UI, 'night', 'session.tsx'), 'utf8');
  assert.match(session, /if \(!event\.altKey \|\| event\.repeat\) return;/);
  assert.match(session, /if \(event\.key\.toLowerCase\(\) !== 'm' && event\.code !== 'KeyM'\) return;/);
  assert.match(session, /window\.addEventListener\('keydown', onKeyDown, true\);/);
  assert.equal((session.match(/addEventListener\('keydown'/g) || []).length, 1, 'only one global keydown binding may be advertised');

  assert.equal(m.DATA_ROOT_ARGUMENT, '--data-root <目录>');
  assert.deepEqual(m.DATA_ROOT_ENTRIES, [
    'config.json（本机配置，脱敏保存）',
    'nai.db（SQLite 设置、策略修订、内容库、记忆与证据）',
    'assets/（肖像、音色、知识文档与素材）',
    'logs/',
    'recordings/',
    'cache/',
  ]);
  assert.ok(m.DATA_ROOT_NOTES.some(note => note.includes('--data-root')));
  assert.ok(m.DATA_ROOT_NOTES.some(note => note.includes('不会自动迁移旧数据')));
  assert.ok(m.DATA_ROOT_NOTES.some(note => note.includes('不读取或显示数据根绝对路径')));
});

test('models task tab and system settings render the read-only blocks without new commands', () => {
  const ops = fs.readFileSync(path.join(UI, 'night', 'pages-ops.tsx'), 'utf8');
  const taskModel = fs.readFileSync(path.join(UI, 'night', 'task-routing-model.ts'), 'utf8');
  const settingsModel = fs.readFileSync(path.join(UI, 'night', 'settings-model.ts'), 'utf8');
  const ui = fs.readFileSync(path.join(UI, 'night', 'ui.tsx'), 'utf8');

  assert.match(ops, /import \{ buildTaskRouting, TASK_ROUTING_UNAVAILABLE \} from '\.\/task-routing-model';/);
  assert.match(ops, /import \{ DATA_ROOT_ARGUMENT, DATA_ROOT_ENTRIES, DATA_ROOT_NOTES, SHORTCUT_NOTE, SHORTCUT_ROWS \} from '\.\/settings-model';/);
  assert.doesNotMatch(ops, /ROUTE_NOTE/);
  assert.match(ops, /aria-label="任务分配总览"/);
  assert.match(ops, /\['asr', 'ASR 语音识别'\]/);
  assert.match(ops, /\{tab === 'asr' && <AsrSettings \/>\}/);
  assert.match(ops, /buildTaskRouting\(\{/);
  assert.match(ops, /tts, llm, visual: s\.visual \?\? null, visualPrepared: s\.view\.visualPrepared/);
  assert.match(ops, /read<TtsCatalog>\('tts_settings'\)/);
  assert.match(ops, /read<LlmCatalog>\('semantic_settings'\)/);
  assert.match(ops, /String\(reason\) !== 'BUSY'/);
  assert.match(ops, /\{request: \{action: 'read'\}\}/);
  assert.doesNotMatch(ops, /Promise\.allSettled/);
  assert.match(ops, /<Note>\{view\.unavailable\}<\/Note>/);
  assert.match(ops, /前往 \{ROUTE_TAB_LABELS\[row\.tab\]\}/);
  assert.match(ops, /任务分配仅在桌面宿主可读取本机模型配置/);
  assert.match(ops, /<Card title="快捷键" ariaLabel="快捷键">/);
  assert.match(ops, /<Card title="数据位置" ariaLabel="数据位置">/);
  assert.match(ops, /\{SHORTCUT_ROWS\.map\(/);
  assert.match(ops, /\{DATA_ROOT_ENTRIES\.map\(/);
  assert.match(ops, /\{DATA_ROOT_NOTES\.map\(/);
  assert.match(ui, /ariaLabel\?: string/);

  const known = new Set(JSON.parse(fs.readFileSync('schemas/workbench/commands.json', 'utf8')).commands.map(c => c.name));
  const commands = [...ops.matchAll(/'([a-z][a-z0-9_]*)'/g)].map(m => m[1]).filter(name => known.has(name));
  assert.deepEqual([...new Set(commands)], ['tts_settings', 'semantic_settings']);
  assert.doesNotMatch(ops, /action: 'save'|action: 'activate'|action: 'configure/);

  assert.doesNotMatch(taskModel.replace(/\/\/.*$/gm, ''), /__TAURI__|v561_|fetch\(|invoke\(|from 'react'/);
  assert.doesNotMatch(settingsModel.replace(/\/\/.*$/gm, ''), /__TAURI__|v561_|fetch\(|invoke\(|from 'react'/);
});

test('walkthrough asserts the new settings blocks and no longer treats task routing as a placeholder', () => {
  const pages = fs.readFileSync(path.join('scripts', 'check-workbench-pages.mjs'), 'utf8');
  assert.doesNotMatch(pages, /\{label: '任务分配', off:/);
  assert.match(pages, /settings block missing/);
  for (const needle of ['快捷键', 'Alt+M', '仅此一项键盘快捷键', '数据位置', '--data-root']) {
    assert.ok(pages.includes(needle), 'walkthrough missing ' + needle);
  }
  assert.match(pages, /task routing missing/);
  assert.match(pages, /任务分配总览/);
  assert.match(pages, /已汇总 3 项默认配置/);
  assert.match(pages, /task routing still loading/);
});
