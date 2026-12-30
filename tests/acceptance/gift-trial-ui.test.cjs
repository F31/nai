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

function loadGiftTrialModel() {
  return loadNightModule('gift-trial-model.ts');
}

function defaultPolicy() {
  return loadNightModule('policy-trial-model.ts').normalizeGift({});
}

test('gift trial renderer mirrors the host template rules and never reinterprets text', () => {
  const m = loadGiftTrialModel();
  const vars = { nick: '{数量}', item: '鲜花', units: '2' };
  assert.deepEqual(m.renderGiftTemplate('{昵称}，谢谢{数量}份{礼物}', vars), { ok: true, text: '{数量}，谢谢2份鲜花' });
  assert.deepEqual(m.renderGiftTemplate('谢谢{昵称}送来的{礼物}！', { nick: '观众', item: '玫瑰', units: '1' }),
    { ok: true, text: '谢谢观众送来的玫瑰！' });
  const unknown = m.renderGiftTemplate('{未知}{礼物}', vars);
  assert.equal(unknown.ok, false);
  assert.match(unknown.error, /未知占位符 \{未知\}/);
  const stray = m.renderGiftTemplate('谢谢}大家{礼物}', vars);
  assert.equal(stray.ok, false);
  const unclosed = m.renderGiftTemplate('谢谢{昵称', vars);
  assert.equal(unclosed.ok, false);
  const long = m.renderGiftTemplate('{昵称}收下了{礼物}', { nick: '字'.repeat(300), item: '玫瑰', units: '1' });
  assert.equal(long.ok, false);
  assert.match(long.error, /256/);
});

test('gift draft validation mirrors the host policy checks with readable problems', () => {
  const m = loadGiftTrialModel();
  const policy = defaultPolicy();
  assert.deepEqual(m.validateGiftPolicy(policy, ''), []);
  assert.deepEqual(m.validateGiftPolicy(policy, '玫瑰、 星星'), []);
  assert.ok(m.validateGiftPolicy({ ...policy, ordinary: '谢谢大家' }, '').some(p => p.includes('普通礼物话术必须包含 {礼物}。')));
  assert.ok(m.validateGiftPolicy({ ...policy, welcome: '欢迎{礼物}' }, '').some(p => p.includes('进房问候话术不能包含 {礼物}。')));
  assert.ok(m.validateGiftPolicy({ ...policy, like: '谢谢大家的点赞' }, '').some(p => p.includes('点赞致谢话术必须包含 {数量}。')));
  assert.ok(m.validateGiftPolicy({ ...policy, merge_secs: 11 }, '').some(p => p.includes('普通礼物合并窗口须为 0–10')));
  assert.ok(m.validateGiftPolicy({ ...policy, welcome_secs: 11 }, '').some(p => p.includes('进房问候合并窗口须为 0–10')));
  assert.ok(m.validateGiftPolicy({ ...policy, follow_secs: 26 }, '').some(p => p.includes('关注感谢合并窗口须为 0–25')));
  assert.ok(m.validateGiftPolicy({ ...policy, like_secs: 0 }, '').some(p => p.includes('点赞致谢窗口须为 1–25')));
  assert.ok(m.validateGiftPolicy({ ...policy, like_secs: 26 }, '').some(p => p.includes('点赞致谢窗口须为 1–25')));
  assert.ok(m.validateGiftPolicy({ ...policy, like_min: 0 }, '').some(p => p.includes('点赞致谢阈值须为 1–100000')));
  assert.ok(m.validateGiftPolicy({ ...policy, like_min: 100001 }, '').some(p => p.includes('点赞致谢阈值须为 1–100000')));
  assert.ok(m.validateGiftPolicy({ ...policy, merge_secs: 1.5 }, '').some(p => p.includes('普通礼物合并窗口须为 0–10')));
  assert.ok(m.validateGiftPolicy({ ...policy, ordinary: '谢'.repeat(97) + '{礼物}' }, '').some(p => p.includes('普通礼物话术最多 96 字')));
  assert.ok(m.validateGiftPolicy(policy, '花'.repeat(33)).some(p => p.includes('超过 32 字')));
  assert.ok(m.validateGiftPolicy(policy, '鲜\u0001花').some(p => p.includes('不能包含控制字符')));
  assert.ok(m.validateGiftPolicy(policy, Array.from({ length: 17 }, (_, i) => `礼${i}`).join('、')).some(p => p.includes('最多 16 个')));
  assert.deepEqual(m.validateGiftPolicy(policy, Array.from({ length: 16 }, (_, i) => `礼${i}`).join('、')), []);
});

test('gift trial picks priority, ordinary, merged, welcome, follow and like rules from the draft', () => {
  const m = loadGiftTrialModel();
  const base = defaultPolicy();
  const policy = { ...base, priority_gifts: ['玫瑰'], priority: '{昵称}，谢谢{数量}份{礼物}' };
  const ordinary = m.trialGiftDraft(base, '', { kind: 'gift', nick: '观众', item: '鲜花', count: 1 });
  assert.equal(ordinary.ok, true);
  assert.equal(ordinary.text, '谢谢观众送来的鲜花！');
  assert.match(ordinary.rule, /^普通礼物话术（未命中重点礼物名称 未指定）$/);
  const priority = m.trialGiftDraft(policy, '玫瑰', { kind: 'gift', nick: '小明', item: '玫瑰', count: 2 });
  assert.equal(priority.ok, true);
  assert.equal(priority.text, '小明，谢谢2份玫瑰');
  assert.match(priority.rule, /^重点礼物话术（「玫瑰」在重点礼物名称 玫瑰 中）$/);
  const merged = m.trialGiftDraft(policy, '玫瑰', { kind: 'merged', item: '鲜花', count: 3 });
  assert.equal(merged.ok, true);
  assert.equal(merged.text, '谢谢大家送来的鲜花，共3份！');
  assert.match(merged.rule, /3 秒窗口内累计 3 份/);
  const noMerge = m.trialGiftDraft({ ...base, merge_secs: 0 }, '', { kind: 'merged', item: '鲜花', count: 2 });
  assert.equal(noMerge.ok, false);
  assert.match(noMerge.error, /合并窗口为 0/);
  const priorityMerged = m.trialGiftDraft(policy, '玫瑰', { kind: 'merged', item: '玫瑰', count: 2 });
  assert.equal(priorityMerged.ok, false);
  assert.match(priorityMerged.error, /重点礼物.*不合并/);

  const welcomeOne = m.trialGiftDraft(base, '', { kind: 'welcome', nick: '小明', item: '', count: 1 });
  assert.equal(welcomeOne.ok, true);
  assert.equal(welcomeOne.text, '欢迎小明进入直播间！');
  assert.match(welcomeOne.rule, /进房问候话术（单人；窗口 3 秒）/);
  const welcomeMany = m.trialGiftDraft({ ...base, welcome: '欢迎{昵称}，共{数量}人' }, '', { kind: 'welcome', nick: '小明', item: '', count: 3 });
  assert.equal(welcomeMany.ok, true);
  assert.equal(welcomeMany.text, '欢迎大家，共3人');
  assert.match(welcomeMany.rule, /合并 3 人/);

  const follow = m.trialGiftDraft({ ...base, follow: '感谢{昵称}，共{数量}人' }, '', { kind: 'follow', nick: '小明', item: '', count: 5 });
  assert.equal(follow.ok, true);
  assert.equal(follow.text, '感谢大家，共5人');
  assert.match(follow.note, /最多 4 人一句/);

  const likeLow = m.trialGiftDraft(base, '', { kind: 'like', nick: '', item: '', count: 5 });
  assert.equal(likeLow.ok, true);
  assert.equal(likeLow.text, '谢谢大家的点赞，已经5个啦，喜欢就点个关注！');
  assert.match(likeLow.rule, /阈值 20 次 \/ 窗口 20 秒/);
  assert.match(likeLow.note, /未达阈值 20/);
  const likeHigh = m.trialGiftDraft(base, '', { kind: 'like', nick: '', item: '', count: 66 });
  assert.match(likeHigh.note, /已达阈值 20/);

  assert.equal(m.trialGiftDraft(base, '', { kind: 'gift', nick: '观众', item: '鲜花', count: 0 }).ok, false);
  assert.equal(m.trialGiftDraft(base, '', { kind: 'gift', nick: '观众', item: '鲜花', count: 1.5 }).ok, false);
  assert.equal(m.trialGiftDraft(base, '', { kind: 'gift', nick: '观众', item: '', count: 1 }).ok, false);
  assert.match(m.trialGiftDraft(base, '', { kind: 'merged', item: '鲜花', count: 1 }).error, /至少需要 2 份/);
});

test('gift form wires the draft trial with existing fields and no extra command', () => {
  const panels = fs.readdirSync(path.join(UI, 'night'))
    .filter(name => /^panels-.*\.tsx$/.test(name))
    .sort()
    .map(name => fs.readFileSync(path.join(UI, 'night', name), 'utf8'))
    .join('\n');
  const model = fs.readFileSync(path.join(UI, 'night', 'gift-trial-model.ts'), 'utf8');
  const trialPage = fs.readFileSync(path.join(UI, 'night', 'policy-trial.tsx'), 'utf8');
  assert.match(panels, /import \{ GIFT_TRIAL_KINDS, trialGiftDraft, validateGiftPolicy \} from '\.\/gift-trial-model'/);
  assert.equal((panels.match(/configure_gifts/g) || []).length, 1, 'trial must not add a save path');
  for (const id of ['gift-trial-kind', 'gift-trial-nick', 'gift-trial-item', 'gift-trial-count', 'gift-trial-run']) {
    assert.ok(panels.includes(`id="${id}"`), 'missing trial control ' + id);
  }
  assert.match(panels, /aria-label="致谢试算草稿"/);
  assert.match(panels, /aria-label="致谢草稿校验"/);
  assert.match(panels, /aria-label="致谢试算结果"/);
  assert.match(panels, /validateGiftPolicy\(policy as GiftPolicyLike, labels\)/);
  assert.match(panels, /trialGiftDraft\(policy as GiftPolicyLike, labels/);
  assert.match(panels, /试算不保存、不播报、不修改已应用策略/);
  assert.match(panels, /草稿尚未生效/);
  assert.match(panels, /按当前草稿话术试算一次模拟互动/);
  assert.match(trialPage, /表单内含草稿试算/);
  assert.doesNotMatch(model.replace(/\/\*[\s\S]*?\*\/|\/\/.*$/gm, ''), /__TAURI__|v561_|fetch\(|invoke\(/);
  assert.match(model, /export function renderGiftTemplate\(/);
  assert.match(model, /export function validateGiftPolicy\(/);
  assert.match(model, /export function trialGiftDraft\(/);
});
