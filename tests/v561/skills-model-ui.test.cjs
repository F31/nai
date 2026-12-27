const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');
const BIN = path.resolve('apps/workbench-desktop/src/bin');

function loadSkillsModel() {
  const oldTs = Module._extensions['.ts'];
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', 'skills-model.ts'));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
  }
}

const emptyRaw = {
  qa: { published_revision: null, has_draft: false, entries: [] },
  inbox: { address: 'http://127.0.0.1:8796', listening: false, stream_connected: false },
  library: { references: [], entries: 0, remaining_in_round: 0, checkpoint: null },
  story: { generator_ready: false, permit_open: true, view: { topic: '', branches: [], history_len: 0 } },
  memory: { view: { domains: Array(7).fill('d'), entries: [], tombstone_count: 0, history_len: 0, prefetch_epoch: 0 } },
  safety: { view: { lifecycle: null, session_id: null, output: 'muted', recovery: 'clear', policy: null, calls_used: 0, calls_failed: 0, calls_unknown_cost: 0, batch_authorized: false } },
  evidence: { session: null, event_count: 0, request_ids: [] },
};

test('empty local state lists every skill with dependencies and disabled reasons', () => {
  const m = loadSkillsModel();
  const rows = m.buildSkills(emptyRaw);
  assert.deepEqual(rows.map(r => r.key), ['qa', 'interact', 'library', 'story', 'memory', 'unattended', 'evidence']);
  const byKey = Object.fromEntries(rows.map(r => [r.key, r]));
  assert.equal(byKey.qa.state, 'blocked');
  assert.equal(byKey.qa.blocked, '尚未发布已确认 FAQ');
  assert.match(byKey.qa.input, /已确认 FAQ 0 条 · 发布修订 未发布/);
  assert.equal(byKey.interact.blocked, '弹幕收件未启动');
  assert.equal(byKey.library.blocked, '未授权任何内容目录');
  assert.equal(byKey.story.blocked, '文本模型未授权');
  assert.equal(byKey.memory.state, 'ready');
  assert.equal(byKey.memory.blocked, '');
  assert.match(byKey.memory.input, /域 7 · 条目 0 · 墓碑 0/);
  assert.equal(byKey.unattended.blocked, '未开始无人值守会话');
  assert.equal(byKey.evidence.blocked, '尚未开始场次台账');
  assert.equal(byKey.evidence.input, '尚无场次台账');
  for (const row of rows) {
    assert.ok(row.permission && row.cost && row.dependency && row.detail, row.key + ' metadata missing');
    assert.ok(['可用', '受限', '读取失败', '未读取'].includes(row.stateText));
  }
  assert.deepEqual(m.skillCounts(rows), { total: 7, ready: 1, blocked: 6, error: 0, pending: 0 });
});

test('active snapshots report real inputs and blocked reasons', () => {
  const m = loadSkillsModel();
  const raw = {
    qa: { published_revision: 2, has_draft: true, entries: [{}, {}, {}] },
    inbox: { address: 'http://127.0.0.1:8796', listening: true, stream_connected: true, stream_reconnecting: false,
      room_name: '夜航电台', room_live: true, muted: false, takeover: false, auto_speak: true, auto_gifts: true,
      auto_welcome: false, auto_follow: false, auto_like: true, queued_reviews: 2,
      conversation_preferences: { mode: 'mixed' } },
    library: { references: [{ path: 'D:/a', status: null, files: 2 }, { path: 'D:/b', status: 'NARRATIVE_REFERENCE_UNAVAILABLE', files: 0 }],
      entries: 4, remaining_in_round: 3, checkpoint: { content_id: 'c1', pending: true } },
    story: { generator_ready: true, permit_open: true, view: { topic: '灯塔', branches: [1, 2], history_len: 5, last_failure: null } },
    memory: { view: { domains: ['a', 'b'], entries: [{}, {}], tombstone_count: 1, history_len: 3, resume: { program_id: 'p' }, prefetch_epoch: 4 } },
    safety: { view: { lifecycle: 'running', session_id: 's-1', output: 'armed', recovery: 'clear',
      policy: { call_cap: 200 }, calls_used: 1, calls_failed: 0, calls_unknown_cost: 0, batch_authorized: false } },
    evidence: { session: { session_id: 's-1' }, event_count: 3, request_ids: ['a', 'b'] },
  };
  const rows = m.buildSkills(raw);
  const byKey = Object.fromEntries(rows.map(r => [r.key, r]));
  assert.equal(byKey.qa.state, 'ready');
  assert.match(byKey.qa.input, /已确认 FAQ 3 条 · 发布修订 2 · 有未发布草稿/);
  assert.equal(byKey.interact.state, 'ready');
  assert.match(byKey.interact.input, /桥 http:\/\/127\.0\.0\.1:8796 · 房间 夜航电台 · 房间直播中 · 收件已启动 · 已连接 · 模式 混合 · 待审 2/);
  assert.equal(byKey.interact.permission, '自动动作：自动播报 / 自动致谢 / 自动点赞；始终受静音与接管约束。');
  assert.equal(byKey.library.state, 'blocked');
  assert.equal(byKey.library.blocked, '1 个授权目录失效或已过期');
  assert.match(byKey.library.input, /续讲断点 c1（待确认）/);
  assert.equal(byKey.story.state, 'ready');
  assert.match(byKey.story.input, /主题 灯塔 · 分支 2 · 已提交句 5/);
  assert.equal(byKey.memory.state, 'ready');
  assert.match(byKey.memory.input, /续讲游标 有 · 预取 epoch 4/);
  assert.equal(byKey.unattended.state, 'ready');
  assert.equal(byKey.unattended.cost, '调用 1/200 · 失败 0 · 费用未知 0');
  assert.equal(byKey.unattended.permission, '静音与接管绝对优先；输出已显式武装 · 未授权批量调用。');
  assert.equal(byKey.unattended.input, '会话 s-1 · 生命周期 运行中 · 输出 已武装 · 恢复 无需恢复');
  assert.equal(byKey.evidence.state, 'ready');
  assert.equal(byKey.evidence.input, '场次 s-1 · 事件 3 · 可追踪请求 2');
  assert.deepEqual(m.skillCounts(rows), { total: 7, ready: 6, blocked: 1, error: 0, pending: 0 });

  const muted = m.buildSkills({...raw, inbox: {...raw.inbox, muted: true, auto_speak: false, auto_gifts: false, auto_like: false}}).find(r => r.key === 'interact');
  assert.equal(muted.blocked, '已静音');
  assert.match(muted.permission, /自动动作：全部关闭/);
  const takeover = m.buildSkills({...raw, inbox: {...raw.inbox, takeover: true}}).find(r => r.key === 'interact');
  assert.equal(takeover.blocked, '已接管');
  const reconnecting = m.buildSkills({...raw, inbox: {...raw.inbox, stream_connected: false, stream_reconnecting: true}}).find(r => r.key === 'interact');
  assert.equal(reconnecting.blocked, '弹幕桥重连中');
  const offline = m.buildSkills({...raw, inbox: {...raw.inbox, stream_connected: false, stream_reconnecting: false}}).find(r => r.key === 'interact');
  assert.equal(offline.blocked, '弹幕桥未连接');

  const noContent = m.buildSkills({...raw, library: {...raw.library, references: [{path: 'D:/a', status: null, files: 1}], entries: 0}}).find(r => r.key === 'library');
  assert.equal(noContent.blocked, '授权目录内没有可讲内容');
  const noModel = m.buildSkills({...raw, story: {...raw.story, generator_ready: false}}).find(r => r.key === 'story');
  assert.equal(noModel.blocked, '文本模型未授权');
  const busyPermit = m.buildSkills({...raw, story: {...raw.story, permit_open: false}}).find(r => r.key === 'story');
  assert.equal(busyPermit.blocked, '主线许可占用或已静音');

  const mutedOut = m.buildSkills({...raw, safety: {view: {...raw.safety.view, output: 'muted'}}}).find(r => r.key === 'unattended');
  assert.equal(mutedOut.blocked, '输出未武装（保持静音）');
  const needRecovery = m.buildSkills({...raw, safety: {view: {...raw.safety.view, recovery: 'required'}}}).find(r => r.key === 'unattended');
  assert.equal(needRecovery.blocked, '静音后需重检并显式武装');
  const ended = m.buildSkills({...raw, safety: {view: {...raw.safety.view, lifecycle: 'ended'}}}).find(r => r.key === 'unattended');
  assert.equal(ended.blocked, '会话已结束，不能沿用原许可');
  const hard = m.buildSkills({...raw, safety: {view: {...raw.safety.view, lifecycle: 'hard-deadline'}}}).find(r => r.key === 'unattended');
  assert.equal(hard.blocked, '已达硬截止，输出保持静音');
});

test('source errors and missing snapshots are shown without inventing state', () => {
  const m = loadSkillsModel();
  const rows = m.buildSkills({ errors: { qa: '正在处理，请稍候；需要中断可点击停止。', evidence: '尚未开始场次台账；请先到直播复盘开始场次。' } });
  const byKey = Object.fromEntries(rows.map(r => [r.key, r]));
  assert.equal(byKey.qa.state, 'error');
  assert.equal(byKey.qa.stateText, '读取失败');
  assert.equal(byKey.qa.tone, 'pink');
  assert.equal(byKey.qa.input, '未读取');
  assert.equal(byKey.qa.blocked, '正在处理，请稍候；需要中断可点击停止。');
  assert.equal(byKey.qa.permission, m.SKILL_META.qa.permission);
  assert.equal(byKey.interact.state, 'pending');
  assert.equal(byKey.interact.stateText, '未读取');
  assert.equal(byKey.evidence.state, 'error');
  assert.deepEqual(m.skillCounts(rows), { total: 7, ready: 0, blocked: 0, error: 2, pending: 5 });
});

test('skills page only reads existing status commands and exposes no fake toggles', () => {
  const source = fs.readFileSync(path.join(UI, 'night', 'skills.tsx'), 'utf8');
  const model = fs.readFileSync(path.join(UI, 'night', 'skills-model.ts'), 'utf8');
  const shell = fs.readFileSync(path.join(UI, 'night', 'shell.tsx'), 'utf8');
  const plan = fs.readFileSync(path.join(UI, 'night', 'pages-plan.tsx'), 'utf8');
  const rust = fs.readFileSync(path.join(BIN, 'v561_voice_workbench.rs'), 'utf8');
  const handler = rust.slice(rust.indexOf('.invoke_handler(tauri::generate_handler!['), rust.indexOf('.invoke_handler(tauri::generate_handler![') + 4000);

  assert.match(shell, /import \{ SkillsPage \} from '\.\/skills';/);
  assert.doesNotMatch(plan, /export function SkillsPage/);
  const commands = [...source.matchAll(/command: '([a-z0-9_]+)'/g)].map(match => match[1]);
  assert.deepEqual(commands, [
    'v561_confirmed_faq_catalog', 'v561_live_inbox', 'v561_narrative_library', 'v561_story_skill',
    'v561_memory', 'v561_unattended_safety', 'v561_session_evidence',
  ]);
  for (const command of commands) assert.ok(handler.includes(command + ','), command + ' not registered');
  for (const action of ['read', 'status', 'list']) assert.ok(source.includes(`action: '${action}'`) || source.includes(`action: '${action}'`));
  assert.doesNotMatch(source, /action: '(save|publish|set|enable|disable|arm|begin)/);
  assert.match(source, /停用原因/);
  assert.match(source, /权限/);
  assert.match(source, /成本/);
  assert.match(source, /依赖/);
  assert.match(source, /模型不能自行授权/);
  const fields = [...source.matchAll(/field: '([a-z]+)', command/g)].map(match => match[1]);
  assert.deepEqual(fields, ['qa', 'inbox', 'library', 'story', 'memory', 'safety', 'evidence']);
  assert.match(model, /raw\.inbox/);
  assert.match(model, /raw\.safety/);
  assert.match(model, /SKILL_ORDER/);
});
