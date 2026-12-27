# 2026-12-27 V6.1 角色与人设：角色试读草稿与回复规则编辑（补齐「角色与人设无独立试读区」遗留）

## 1. 范围与结论

上一轮之后走查 §2「智能体 / 角色与人设」仍登记为「已接入（沿用面板）｜无独立角色版本号与试读区，由人设/规则面板承载」，且角色页的「评论互动」卡只能改人设与回复风格——回复规则、屏蔽词、单条字数上限、拒答话术与是否播报拒答只在运行面「回复规则」抽屉里可改，角色页看不到也改不了。本轮在角色页补齐这些字段的编辑，并加入纯前端的**角色试读**草稿试读（不改 Rust 源码、命令名、权限、protobuf、OpenSpec 与 34 ACC）：

- 新增纯函数模块 `apps/workbench-desktop/ui/night/persona-trial-model.ts`：`splitBlockedWords` 与表单/抽屉一致的 `[\n、，,]` 切分去重；`validatePersonaDraft` 镜像 `ConversationPreferences::normalize` 的边界（人设 ≤240 字、回复规则 ≤480 字并允许 `\n` 拒绝其他控制字符、屏蔽词每个 ≤32 字无控制字符且最多 64 个、回复字数上限 16–96 整数、拒答话术 ≤96 字无控制字符）；`trialPersonaDraft` 镜像宿主确定性闸门——评论命中屏蔽词在智能处理下以 `rule_blocked` 跳过、模型回复经出口守门（字数 ≤上限或默认 96 且不含屏蔽词，否则 `reply_blocked` 不播报）、拒答按 `speak_refusal` 播报自定义/默认拒答或标记「需人工」，并按互动模式给出分流走向。
- `apps/workbench-desktop/ui/night/panels.tsx` 的 `ConversationSettings`（角色与人设页与运行面共用）：新增回复规则 `#conversation-rules`、合规基线说明、屏蔽词 `#conversation-blocked-words`、单条字数上限 `#conversation-max-chars`、是否播报拒答 `speak_refusal`、拒答话术 `#conversation-refusal`（不播报时禁用）；保存仍为带 `expectedRevision` 的 `configure_conversation`，成功后回填屏蔽词草稿。差异块改为对 `draftPrefs` 计算；表单内新增「角色试读」区：模拟评论 `#persona-trial-comment`、可选模拟模型回复 `#persona-trial-reply`、试读校验列表（`aria-label="角色试读校验"`）、试读按钮 `#persona-trial-run`、结果块（`aria-label="角色试读结果"`）与固定说明「草稿尚未生效：仅为试读，不保存、不播报、不修改已应用修订 N。」
- `apps/workbench-desktop/ui/night/pages-plan.tsx`：「角色与人设」页底部说明改为「本页的表达风格、回复规则、屏蔽词与拒答保存后按互动修订生效，可在「评论互动」卡内先试读草稿；自动播报与礼物致谢在「自主直播策略 → 互动规则」中配置。」
- 新增 `tests/v561/persona-trial-ui.test.cjs`（3 项），`tests/v561/policy-trial-ui.test.cjs` 的差异块断言同步为 `diffPrefs(baseline, draftPrefs)`；`scripts/check-v561-pages.mjs` 新增 WebView2 场景 `runPersonaTrialScenario` 并接入 `persona` 判定。

## 2. 设计与实现

- 模型 `persona-trial-model.ts`（纯函数，无 React/native/命令依赖，仅复用 `policy-trial-model.ts` 的 `DEFAULT_REFUSAL`、`MODE_LABELS`、`ConversationMode`）：
  - 常量：`PERSONA_MAX_CHARS=240`、`RULES_MAX_CHARS=480`、`REFUSAL_MAX_CHARS=96`、`REPLY_CHARS_HARD_LIMIT=96`、`REPLY_CHARS_MIN_LIMIT=16`、`BLOCKED_WORD_MAX_CHARS=32`、`BLOCKED_WORDS_MAX=64`。
  - `validatePersonaDraft(draft)`：按 Unicode 码点计数（与 Rust `char` 一致）；人设/规则按 trim 后长度与 `Cc` 控制字符（换行除外）检查；屏蔽词逐项检查超长/控制字符，去重后超过 64 个报总数；字数上限允许 `null`（不设上限，按硬上限 96），设置时必须为 16–96 整数；拒答话术 trim 后 ≤96 字且无控制字符。返回中文问题列表。
  - `trialPersonaDraft(draft, commentText, replyText)` 返回 `{verdict, headline, details, route, refusal}`：
    - `blocked_comment`：评论命中屏蔽词 →「评论被跳过，不回应（rule_blocked）。」「评论命中屏蔽词：…。」「智能处理下命中屏蔽词的评论在进入 FAQ 或文本模型之前直接跳过。」，走向「评论已被拦截，不进入『{模式}』分流。」；
    - `comment_only`：评论通过且未填模拟回复 →「评论通过屏蔽词检查；未填写模拟回复，未检查出口。」；
    - `blocked_reply`：回复超过上限（或默认 96）或命中屏蔽词 →「模拟回复不会播报（reply_blocked）。」并逐条列出超限字数/命中屏蔽词与出口守门说明（两者可并列）；
    - `pass`：回复 ≤上限且未命中屏蔽词 →「模拟回复通过出口守门，可进入播报。」「模拟回复 N 字，未超过上限 L 字，且未命中屏蔽词。」；
    - 走向按模式：业务问答只用已确认 FAQ、未命中不回答也不调用模型；闲聊不查 FAQ 交模型；混合先查 FAQ 再交模型。拒答行按 `speakRefusal` 输出自定义/默认拒答话术或「不播报拒答，评论标记『需人工』。」。
- 界面 `panels.tsx` `ConversationSettings`：
  - 新增本地状态 `words`（屏蔽词草稿文本）、`trialComment`（默认 `'你好，今天播什么？'`）、`trialReply`（默认空）、`trial`（上次试读结果）；`prefs` 变化时同步 `words`。
  - 保存：`update` 传 `{...prefs, blocked_words: splitBlockedWords(words)}`，失败仍沿用既有错误文案；成功后在回包上同步 `words`。
  - 差异：`draftPrefs = prefs ? {...prefs, blocked_words: splitBlockedWords(words)} : undefined`，`dirty`/`changes = diffPrefs(baseline, draftPrefs)`，差异块仍显示「待应用修改 N 项（修订 {revision} → {revision + 1}；保存后立即替换本场已应用设置）」。
  - 校验与试读：`draftProblems = prefs ? validatePersonaDraft(trialDraft) : []`；输入或 `prefs` 变动即清除上次结果；有校验问题时列出并禁用试读按钮；评论为空时提示「请先填写模拟评论后再试读。」；`runTrial()` 仅在 `prefs && !draftProblems.length && trialComment.trim()` 时计算并显示结果。说明行明确：只检查确定性规则（屏蔽词禁区、回复字数上限、拒答与分流走向），不调用模型、不保存、不播报、不修改已应用修订；回复风格只影响称呼/语气/措辞，回复规则仅在合规基线与分流规则之内生效，冲突以基线为准，实际回复文本由模型在判定时生成。
  - 不新增保存路径：表单仍只有 1 处 `configure_conversation`，继续携带 `expectedRevision: revision`，`POLICY_REVISION_STALE` 仍只重载 `baseline` 与 `revision`、不覆盖草稿。
- 语义与限界：试读为界面侧镜像，宿主 `ConversationPreferences::normalize` 与出口守门（`reply_permitted` / `rule_blocked` / `refusal_text`）仍是权威（不一致时保存会被拒绝并回显 `CONVERSATION_PREFS_INVALID`）；试读不保存、不播报、不改场次与已应用修订；人设与自由规则（回复规则）的语气/判断只由文本模型在判定时按系统提示与合规基线生效，界面侧无法复现，故试读只覆盖屏蔽词准入、出口字数/屏蔽词守门、拒答文案与分流走向，不调用模型；未引入新命令、权限或 protobuf 字段。

## 3. 验证读数

| 项 | 结果 |
| --- | --- |
| `node --test tests/v561/*.test.cjs`（带 `NAI_CONTRACT_PYTHON`；新增 `persona-trial-ui.test.cjs` 3 项） | **50 passed / 0 failed**（上轮 47） |
| `node scripts/build-v561-voice.mjs` | 71 模块，css `v561-voice-CT3tAG2A.css` 41.20 kB / js `v561-voice-0t95GXN0.js` 444.44 kB（6.74s） |
| `node scripts/workbench-frontend.mjs` | 通过（6.16s，含既有 chunk 体积提示） |
| 重编 exe `cargo build --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` | 28.64s |
| `cargo clippy --offline --manifest-path apps/workbench-desktop/Cargo.toml --all-targets -- -D warnings` | 通过（11.36s） |
| 双宿主走查 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-persona2` | **pages 32/32 clean**（browser + webview2 `completed`，运行期异常 0）；WebView2 `persona trial: ok`：`blockedComment`/`draftNotSaved`/`replyBlocked`/`replyPassed`/`validationShown`/`validationCleared`/`stillNotSaved`/`diffShown`/`saved`/`restored` 全真；`policy trial: ok`（`revisionOk`/`draftOk`/`giftTrialOk`/`giftValidationOk` 全真），`guard`/`ledger`/`skills` 回归通过。读数：起始修订 2 → 保存 3 → 还原 4；差异块「待应用修改 2 项（修订 2 → 3；保存后立即替换本场已应用设置）：回复规则：（未设置） → 不比较竞对价格，不承诺时效。出口屏蔽词：0 个 → 加微信」；校验问题「当前草稿有 1 项校验问题（保存将被拒绝，请先修正）：单条回复字数上限须为 16–96 的整数。」 |
| 双宿主视口 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out target-windows/tmp/v61-night-ui-both15` | **36/36 场景、90/90 断言**，溢出/越界/遮挡/异常 0 |
| `cargo xtask schema --check` | 35 capabilities / 327 protobuf messages，无漂移 |
| `cargo xtask check --secrets` | 4064 文件、0 诊断工件携带凭据 |
| OpenSpec `validate --all --strict --no-interactive` | 205 passed / 0 failed |
| `node scripts/check-v561-registry.mjs` | 34 ACC，blocked 1 / passed 2 / pending 31（未改） |
| `git diff --check` | CLEAN |

未改 Rust 源码，桌面串行 Rust 单测沿用上轮 **167 passed / 0 failed / 6 ignored**。

## 4. 遗留与下一步

- 试读为界面侧镜像，未通过后端命令出预判结果；若后续宿主 `ConversationPreferences::normalize` 或出口守门（`reply_permitted` / `rule_blocked` / `refusal_text`）规则变化，需要同步 `persona-trial-model.ts` 及其单测（当前样例与 Rust 默认值/边界一致）。
- 人设与回复规则的语气/自由规则只由文本模型在判定时生效，试读不调用模型；在途播放/候选下的真实运行转换属操作员真机场次。
- 操作员真机证据项（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）、TTS/数字人全链路实机界面截图、实施包归档仍未关闭；34 ACC 仍为 2/1/31。
- 走查「部分接入」清单剩余非真机项：`设置 → 系统设置` 快捷键/数据位置区块、`设置 / 模型配置 → 任务分配` 等。

## 5. 提交与 CI

- 功能提交 `d0e1810`（`feat(v61): dry-run persona draft on the persona page`，10 文件 +580 −14）已推送 `dc2fd4f..d0e1810`。
- CI run `52097299970`（head `d0e1810a5cf50e6ba533f20eba497da4ae4ca52d`）双平台 `completed/success`：`created_at=2026-12-27T10:49:16Z`、`updated_at=2026-12-27T11:16:23Z`；Ubuntu `10:49:20Z→11:00:15Z`、Windows `10:49:20Z→11:16:22Z`，两 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `10:50:44Z→10:58:48Z`、Windows `10:51:04Z→11:06:56Z`）。
- 观测窗口 `10:49:40Z→11:20:26Z`：4 分钟稀疏轮询，其中 `10:49:40Z`、`10:57:48Z`、`11:12:16Z` 三次匿名 API 配额提示不据此判态，`11:20:22Z` 读到完成态后直接查询 run 与 jobs 确认。
