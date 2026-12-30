const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

const UI = path.resolve('apps/workbench-desktop/ui');

function loadPersonaTrialModel() {
  const oldTs = Module._extensions['.ts'];
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
  try {
    return require(path.join(UI, 'night', 'persona-trial-model.ts'));
  } finally {
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
  }
}

function baseDraft(overrides = {}) {
  return {mode: 'mixed', persona: '', rules: '', blockedWords: '', maxReplyChars: null, refusal: '', speakRefusal: true, ...overrides};
}

test('persona draft validation mirrors the host conversation preference bounds', () => {
  const m = loadPersonaTrialModel();
  assert.deepEqual(m.validatePersonaDraft(baseDraft()), []);
  assert.deepEqual(m.validatePersonaDraft(baseDraft({
    persona: '简洁\n友好', rules: '不比较竞对\n不承诺时效', blockedWords: '加微信\n刷单', maxReplyChars: 16, refusal: '稍后回答。',
  })), []);
  assert.deepEqual(m.splitBlockedWords('加微信、刷单, 加微信\n\n  '), ['加微信', '刷单']);
  assert.ok(m.validatePersonaDraft(baseDraft({persona: '字'.repeat(241)})).some(p => p.includes('主播表达风格最多 240 字')));
  assert.ok(m.validatePersonaDraft(baseDraft({persona: '友好\u0001'})).some(p => p.includes('控制字符')));
  assert.ok(m.validatePersonaDraft(baseDraft({rules: '规'.repeat(481)})).some(p => p.includes('自定义回复规则最多 480 字')));
  assert.ok(m.validatePersonaDraft(baseDraft({blockedWords: '词'.repeat(33)})).some(p => p.includes('超过 32 字')));
  assert.ok(m.validatePersonaDraft(baseDraft({blockedWords: '加\u0001微信'})).some(p => p.includes('屏蔽词不能包含控制字符')));
  assert.ok(m.validatePersonaDraft(baseDraft({blockedWords: Array.from({length: 65}, (_, i) => `词${i}`).join('\n')})).some(p => p.includes('最多 64 个')));
  assert.deepEqual(m.validatePersonaDraft(baseDraft({blockedWords: Array.from({length: 64}, (_, i) => `词${i}`).join('、')})), []);
  for (const bad of [15, 97, 16.5, Number.NaN]) {
    assert.ok(m.validatePersonaDraft(baseDraft({maxReplyChars: bad})).some(p => p.includes('16–96')), String(bad));
  }
  assert.deepEqual(m.validatePersonaDraft(baseDraft({maxReplyChars: 16})), []);
  assert.deepEqual(m.validatePersonaDraft(baseDraft({maxReplyChars: 96})), []);
  assert.ok(m.validatePersonaDraft(baseDraft({refusal: '字'.repeat(97)})).some(p => p.includes('拒答话术最多 96 字')));
  assert.ok(m.validatePersonaDraft(baseDraft({refusal: '拒\u0001答'})).some(p => p.includes('拒答话术不能包含控制字符')));
});

test('persona trial mirrors comment skip, reply gate, routing and refusal semantics', () => {
  const m = loadPersonaTrialModel();
  const draft = baseDraft({blockedWords: '加微信\n刷单', maxReplyChars: 16, refusal: '稍后请主播解答。', speakRefusal: true});
  const blockedComment = m.trialPersonaDraft(draft, '主播加微信聊', '');
  assert.equal(blockedComment.verdict, 'blocked_comment');
  assert.match(blockedComment.headline, /rule_blocked/);
  assert.ok(blockedComment.details.some(line => line.includes('「加微信」')));
  assert.match(blockedComment.route, /不进入「混合」分流/);
  assert.match(blockedComment.refusal, /播报拒答话术「稍后请主播解答。」/);

  const chat = m.trialPersonaDraft(baseDraft({mode: 'chat'}), '你好', '');
  assert.equal(chat.verdict, 'comment_only');
  assert.match(chat.headline, /评论通过屏蔽词检查/);
  assert.match(chat.route, /闲聊模式：不查 FAQ/);
  assert.match(m.trialPersonaDraft(baseDraft({mode: 'business'}), '你好', '').route, /业务问答模式：只用已确认 FAQ 回答/);
  assert.match(m.trialPersonaDraft(baseDraft({mode: 'mixed'}), '你好', '').route, /混合模式：先查已确认 FAQ/);

  const tooLong = m.trialPersonaDraft(draft, '你好', '欢迎来到直播间，喜欢就点个关注吧！');
  assert.equal(tooLong.verdict, 'blocked_reply');
  assert.match(tooLong.headline, /reply_blocked/);
  assert.ok(tooLong.details.some(line => line.includes('超过单条字数上限 16 字')));
  assert.ok(!tooLong.details.some(line => line.includes('命中屏蔽词')));
  const hit = m.trialPersonaDraft(draft, '你好', '私聊加微信');
  assert.equal(hit.verdict, 'blocked_reply');
  assert.ok(hit.details.some(line => line.includes('模拟回复命中屏蔽词：「加微信」')));
  const both = m.trialPersonaDraft(draft, '你好', '欢迎加微信了解详情，喜欢就点个关注吧！');
  assert.ok(both.details.some(line => line.includes('超过单条字数上限')) && both.details.some(line => line.includes('「加微信」')));

  const pass = m.trialPersonaDraft(draft, '你好', '你好，欢迎来到直播间！');
  assert.equal(pass.verdict, 'pass');
  assert.ok(pass.details.some(line => line.includes('未超过上限 16 字')));
  assert.match(pass.refusal, /播报拒答话术「稍后请主播解答。」/);

  const dflt = m.trialPersonaDraft(baseDraft(), '你好', '字'.repeat(96));
  assert.equal(dflt.verdict, 'pass');
  assert.ok(dflt.details.some(line => line.includes('上限 96 字')));
  assert.match(dflt.refusal, /播报默认拒答话术「这个话题不方便回应，我们聊点别的。」/);
  assert.equal(m.trialPersonaDraft(baseDraft(), '你好', '字'.repeat(97)).verdict, 'blocked_reply');

  const silent = m.trialPersonaDraft(baseDraft({speakRefusal: false}), '你好', '');
  assert.match(silent.refusal, /不播报拒答，评论标记「需人工」/);
});

test('persona page form wires the draft trial, rules and blocked words without a new command', () => {
  const panels = fs.readdirSync(path.join(UI, 'night'))
    .filter(name => /^panels-.*\.tsx$/.test(name))
    .sort()
    .map(name => fs.readFileSync(path.join(UI, 'night', name), 'utf8'))
    .join('\n');
  const model = fs.readFileSync(path.join(UI, 'night', 'persona-trial-model.ts'), 'utf8');
  const page = fs.readFileSync(path.join(UI, 'night', 'pages-plan.tsx'), 'utf8');
  assert.match(panels, /import \{ splitBlockedWords, trialPersonaDraft, validatePersonaDraft \} from '\.\/persona-trial-model'/);
  assert.equal((panels.match(/configure_conversation/g) || []).length, 2, 'only the existing drawer and settings card may save');
  assert.equal((panels.match(/expectedRevision/g) || []).length, 3, 'card, drawer and gift form keep one revision each');
  for (const id of [
    'conversation-rules', 'conversation-blocked-words', 'conversation-max-chars', 'conversation-refusal',
    'persona-trial-comment', 'persona-trial-reply', 'persona-trial-run',
  ]) {
    assert.ok(panels.includes(`id="${id}"`), 'missing control ' + id);
  }
  assert.match(panels, /aria-label="角色试读草稿"/);
  assert.match(panels, /aria-label="角色试读校验"/);
  assert.match(panels, /aria-label="角色试读结果"/);
  assert.match(panels, /validatePersonaDraft\(trialDraft\)/);
  assert.match(panels, /trialPersonaDraft\(trialDraft, trialComment, trialReply\)/);
  assert.match(panels, /不调用模型、不保存、不播报、不修改已应用修订/);
  assert.match(panels, /草稿尚未生效：仅为试读，不保存、不播报、不修改已应用修订/);
  assert.match(panels, /只检查确定性规则/);
  assert.match(page, /可在「评论互动」卡内先试读草稿/);
  assert.doesNotMatch(model.replace(/\/\*[\s\S]*?\*\/|\/\/.*$/gm, ''), /__TAURI__|v561_|fetch\(|invoke\(/);
  assert.match(model, /export function splitBlockedWords\(/);
  assert.match(model, /export function validatePersonaDraft\(/);
  assert.match(model, /export function trialPersonaDraft\(/);
});
