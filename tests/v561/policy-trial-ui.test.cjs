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

test('empty local state shows default applied rules without pretending a model or FAQ exists', () => {
  const m = loadTrialModel();
  const snap = m.buildSnapshot({}, { active: null, models: {} }, { published_revision: null, entries: [], has_draft: false });
  assert.equal(snap.prefs.mode, 'mixed');
  assert.equal(snap.prefs.speak_refusal, true);
  assert.equal(snap.model.active, null);
  assert.equal(snap.faq.published_revision, null);
  const rows = Object.fromEntries(m.appliedRows(snap).map(row => [row.label, row.value]));
  assert.equal(rows['互动模式'], '混合（先查 FAQ，未命中交文本模型）');
  assert.equal(rows['回复风格'], '未设置');
  assert.equal(rows['回复规则'], '未设置');
  assert.equal(rows['出口屏蔽词'], '0 个');
  assert.equal(rows['回复字数上限'], '未设置（默认 96 字）');
  assert.match(rows['拒答文案'], /^默认：这个话题不方便回应/);
  assert.match(rows['拒答文案'], /可播报$/);
  assert.equal(rows['跨场记住送礼互动'], '未开启');
  assert.equal(rows['文本模型'], '未配置（未激活模型）');
  assert.equal(rows['已确认 FAQ'], '尚未发布');
  assert.equal(rows['智能处理 / 自动播报'], '未开启 / 未开启');
  assert.equal(rows['自动致谢'], '未开启');
  assert.equal(rows['合并窗口与阈值'], '普通礼物 3 秒；进房 3 秒；关注 5 秒；点赞 20 次 / 20 秒');
});

test('active snapshot lists real preference, gift, model and FAQ values', () => {
  const m = loadTrialModel();
  const snap = m.buildSnapshot({
    conversation_preferences: {
      mode: 'business', persona: '简洁口语', rules: '先给结论', blocked_words: ['竞品', '广告', '隐私', '第四'],
      max_reply_chars: 64, refusal: '不方便透露。', speak_refusal: false, remember_gifters: true,
    },
    gift_policy: {
      priority_gifts: ['玫瑰'], ordinary: '谢谢{昵称}', priority: '重大感谢{昵称}', merge_secs: 2,
      merged: '合并', welcome: '欢迎{昵称}', welcome_secs: 4, follow: '关注{昵称}', follow_secs: 6,
      like: '赞{数量}', like_min: 50, like_secs: 30,
    },
    smart_review: true, auto_speak: false, conversation: true, mixed: false, voice_mode: true,
    auto_gifts: true, auto_welcome: false, auto_follow: true, auto_like: false,
  }, { active: 'deepseek', models: { deepseek: {}, local: {} } }, { published_revision: 2, entries: [{}, {}], has_draft: true });
  const rows = Object.fromEntries(m.appliedRows(snap).map(row => [row.label, row.value]));
  assert.equal(rows['互动模式'], '业务问答（只回答已发布 FAQ）');
  assert.equal(rows['回复风格'], '简洁口语');
  assert.equal(rows['回复规则'], '先给结论');
  assert.equal(rows['出口屏蔽词'], '4 个：竞品、广告、隐私 等');
  assert.equal(rows['回复字数上限'], '64 字');
  assert.equal(rows['拒答文案'], '不方便透露。 · 不播报');
  assert.equal(rows['跨场记住送礼互动'], '已开启（保留 30 天，最多 256 位）');
  assert.equal(rows['文本模型'], '已激活「deepseek」（共保存 2 个）');
  assert.equal(rows['已确认 FAQ'], '已发布修订 2 · 2 条（另有草稿）');
  assert.equal(rows['智能处理 / 自动播报'], '已开启 / 未开启');
  assert.equal(rows['自动致谢'], '礼物、关注');
  assert.match(rows['礼物致谢话术'], /普通：谢谢\{昵称\}；重点：重大感谢\{昵称\}（重点礼物 玫瑰）/);
  assert.match(rows['合并窗口与阈值'], /普通礼物 2 秒；进房 4 秒；关注 6 秒；点赞 50 次 \/ 30 秒/);
});

test('FAQ preview verdict maps every outcome and mode without inventing replies', () => {
  const m = loadTrialModel();
  const mixed = m.buildSnapshot({}, {}, {});
  const hit = m.trialVerdict({ outcome: 'answer', rule: 'exact_faq', answer: '商品 99 元。', revision: 3 }, mixed);
  assert.equal(hit.text, '命中已确认 FAQ，可回答（FAQ 修订 3）');
  assert.equal(hit.route, '混合模式：先命中 FAQ，直接回答，不再调用文本模型。');
  assert.equal(hit.answer, '商品 99 元。');
  const same = m.trialVerdict({ outcome: 'answer', rule: 'same_participant_topic', answer: 'A', revision: 1 }, mixed);
  assert.match(same.text, /^沿用同一参与者的追问主题，可回答/);
  const miss = m.trialVerdict({ outcome: 'handoff', rule: 'no_confirmed_match', answer: null, revision: null }, mixed);
  assert.equal(miss.text, '无已确认 FAQ 匹配');
  assert.equal(miss.answer, null);
  assert.equal(miss.route, '混合模式：未命中 FAQ 时交由文本模型；当前文本模型未配置，不会生成回复。');
  const clarify = m.trialVerdict({ outcome: 'clarify', rule: 'topic_required', answer: null, revision: 1 }, mixed);
  assert.equal(clarify.text, '需要先澄清所指对象（未命中单条 FAQ）（FAQ 修订 1）');
  assert.equal(clarify.route, '混合模式：FAQ 需先澄清，本次不会转文本模型。');

  const withModel = m.buildSnapshot({}, { active: 'qwen', models: { qwen: {} } }, {});
  const missModel = m.trialVerdict({ outcome: 'handoff', rule: 'no_confirmed_match', answer: null, revision: 1 }, withModel);
  assert.equal(missModel.route, '混合模式：未命中 FAQ 时交由文本模型；已激活文本模型「qwen」，按回复风格与回复规则处理。');

  const biz = m.buildSnapshot({ conversation_preferences: { mode: 'business' } }, {}, {});
  assert.equal(m.trialVerdict({ outcome: 'answer', rule: 'exact_faq', answer: 'a', revision: 1 }, biz).route, '业务问答模式：直接使用已发布 FAQ 回答。');
  assert.equal(m.trialVerdict({ outcome: 'handoff', rule: 'no_confirmed_match', answer: null, revision: null }, biz).route, '业务问答模式只回答已发布 FAQ；未命中不会回答。');
  assert.equal(m.trialVerdict({ outcome: 'clarify', rule: 'topic_required', answer: null, revision: 1 }, biz).route, '业务问答模式：不会转文本模型，需人工补充说明。');

  const chat = m.buildSnapshot({ conversation_preferences: { mode: 'chat' } }, {}, {});
  const chatHit = m.trialVerdict({ outcome: 'answer', rule: 'exact_faq', answer: 'a', revision: 1 }, chat);
  assert.equal(chatHit.route, '闲聊模式不使用 FAQ；当前文本模型未配置，不会生成回复。');
  assert.equal(chatHit.answer, 'a');
  const chatModel = m.buildSnapshot({ conversation_preferences: { mode: 'chat' } }, { active: 'm1', models: { m1: {} } }, {});
  assert.match(m.trialVerdict({ outcome: 'handoff', rule: 'no_confirmed_match', answer: null, revision: null }, chatModel).route, /已激活文本模型「m1」/);
});

test('normalize helpers tolerate bad fields and defaults', () => {
  const m = loadTrialModel();
  const prefs = m.normalizePrefs({ mode: 'bogus', persona: 1, blocked_words: 'x', max_reply_chars: 'y', speak_refusal: 'no' });
  assert.equal(prefs.mode, 'mixed');
  assert.equal(prefs.persona, '');
  assert.deepEqual(prefs.blocked_words, []);
  assert.equal(prefs.max_reply_chars, null);
  assert.equal(prefs.speak_refusal, true);
  const gift = m.normalizeGift(null);
  assert.equal(gift.merge_secs, 3);
  assert.equal(gift.like_min, 20);
  assert.equal(gift.priority_gifts.length, 0);
});

test('pre-save diff lists field-level changes and hides unchanged drafts', () => {
  const m = loadTrialModel();
  const base = m.normalizePrefs({ mode: 'mixed', persona: '口语', rules: '', blocked_words: ['广告'], max_reply_chars: null, refusal: '', speak_refusal: true, remember_gifters: false });
  assert.deepEqual(m.diffPrefs(base, { ...base }), []);
  const changed = m.diffPrefs(base, { ...base, mode: 'business', persona: '更简短', remember_gifters: true, blocked_words: ['广告', '竞品'] });
  assert.deepEqual(changed.map(change => change.label), ['默认纯语音互动模式', '主播表达风格', '跨场记住送礼互动', '出口屏蔽词']);
  assert.deepEqual(changed[0], { label: '默认纯语音互动模式', before: '混合', after: '业务问答' });
  assert.deepEqual(changed[1], { label: '主播表达风格', before: '口语', after: '更简短' });
  assert.deepEqual(changed[2], { label: '跨场记住送礼互动', before: '未开启', after: '已开启' });
  assert.deepEqual(changed[3], { label: '出口屏蔽词', before: '广告', after: '广告、竞品' });
  const hidden = m.diffPrefs(base, { ...base, rules: '先给结论', max_reply_chars: 64, refusal: '拒绝。', speak_refusal: false, blocked_words: [] });
  assert.deepEqual(hidden.map(change => change.label), ['回复规则', '出口屏蔽词', '回复字数上限', '拒答文案', '播报拒答文案']);
  assert.deepEqual(hidden[3], { label: '拒答文案', before: '（默认拒答文案）', after: '拒绝。' });
});

test('gift diff normalizes priority gift labels and reports real field edits', () => {
  const m = loadTrialModel();
  const gift = m.normalizeGift({});
  assert.deepEqual(m.diffGift(gift, '玫瑰， 花', gift, '玫瑰、花'), []);
  const changes = m.diffGift(gift, '', { ...gift, ordinary: '谢谢{昵称}', merge_secs: 5, like_min: 30 }, '玫瑰');
  assert.deepEqual(changes.map(change => change.label), ['重点礼物名称', '普通礼物话术', '普通礼物合并窗口（秒）', '点赞致谢阈值（累计点赞数）']);
  assert.deepEqual(changes[0], { label: '重点礼物名称', before: '（无）', after: '玫瑰' });
  assert.deepEqual(changes[1], { label: '普通礼物话术', before: '谢谢{昵称}送来的{礼物}！', after: '谢谢{昵称}' });
});

test('draft trial copies applied prefs with only the mode overridden and never mutates the snapshot', () => {
  const m = loadTrialModel();
  const snap = m.buildSnapshot({ conversation_preferences: { mode: 'mixed', persona: '口语', blocked_words: ['广告'] } }, {}, {});
  const draft = m.draftPrefs(snap, 'business');
  assert.equal(draft.mode, 'business');
  assert.equal(draft.persona, '口语');
  assert.deepEqual(draft.blocked_words, ['广告']);
  assert.notEqual(draft.blocked_words, snap.prefs.blocked_words);
  assert.equal(snap.prefs.mode, 'mixed');
  assert.equal(m.draftChanged(snap, 'mixed'), false);
  assert.equal(m.draftChanged(snap, 'business'), true);
  assert.equal(m.draftChanged(undefined, 'business'), false);
  const preview = { outcome: 'handoff', rule: 'no_confirmed_match', answer: null, revision: 1 };
  const draftVerdict = m.trialVerdict(preview, m.draftSnapshot(snap, 'business'));
  assert.equal(draftVerdict.route, '业务问答模式只回答已发布 FAQ；未命中不会回答。');
  const appliedVerdict = m.trialVerdict(preview, snap);
  assert.match(appliedVerdict.route, /^混合模式：未命中 FAQ 时交由文本模型/);
  assert.equal(m.modeSummary('chat'), '闲聊（不使用 FAQ，由文本模型回复）');
});

test('policy trial bench is read-only except the explicit revisioned draft apply', () => {
  const trial = fs.readFileSync(path.join(UI, 'night', 'policy-trial.tsx'), 'utf8');
  for (const command of ['live_inbox', 'semantic_settings', 'confirmed_faq_catalog', 'faq_preview']) {
    assert.ok(trial.includes(`'${command}'`), 'missing read command ' + command);
  }
  assert.match(trial, /\{action: 'status'\}/);
  assert.match(trial, /\{request: \{action: 'read'\}\}/);
  assert.match(trial, /不提交任务/);
  assert.match(trial, /仅在桌面宿主可用/);
  assert.equal((trial.match(/configure_conversation/g) || []).length, 1);
  assert.match(trial, /action: 'configure_conversation',[\s\S]{0,180}expectedRevision: snapshot\.revisions\.conversation/);
  assert.match(trial, /POLICY_REVISION_STALE/);
  assert.match(trial, /草稿尚未生效/);
  assert.match(trial, /应用草稿为修订/);
  assert.doesNotMatch(trial, /configure_gifts|confirm_faq|bridge_start|'speak'/);
  const model = fs.readFileSync(path.join(UI, 'night', 'policy-trial-model.ts'), 'utf8');
  assert.match(model, /export function draftPrefs\(/);
  assert.match(model, /export function draftChanged\(/);
  assert.match(model, /export function draftSnapshot\(/);
  const plan = fs.readFileSync(path.join(UI, 'night', 'pages-plan.tsx'), 'utf8');
  assert.match(plan, /import \{ PolicyTrial \} from '\.\/policy-trial'/);
  assert.match(plan, /<PolicyTrial \/>/);
  assert.match(plan, /card title="当前边界"|title="当前边界"/);
  const panels = fs.readdirSync(path.join(UI, 'night'))
    .filter(name => /^panels-.*\.tsx$/.test(name))
    .sort()
    .map(name => fs.readFileSync(path.join(UI, 'night', name), 'utf8'))
    .join('\n');
  assert.match(panels, /diffPrefs\(baseline, draftPrefs\)/);
  assert.match(panels, /diffGift\(baseline\.policy, baseline\.labels, policy, labels\)/);
  assert.match(panels, /待应用修改/);
  assert.match(panels, /保存后立即应用/);
});
