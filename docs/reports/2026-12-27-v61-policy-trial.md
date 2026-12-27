# 2026-12-27 V6.1 自主直播策略：策略试验台与保存前差异预览

## 1. 范围与结论

补齐 [P0 1.1 走查记录](2026-12-27-v61-p8-1-1-walkthrough.md) §2 与 §7 登记的缺口「无独立策略试算界面、运行中修改无差异预览」。

先核对后端能力：Rust 源码、命令清单与契约里**没有**独立的策略修订、试算或「生效点」接口；既有可复用的只读能力只有 `v561_live_inbox {action:'status'}`（`conversation_preferences`、`gift_policy`、`smart_review`、`auto_speak`、`auto_gifts/auto_welcome/auto_follow/auto_like` 等标志）、`v561_semantic_settings {request:{action:'read'}}`（`active`、`models`）、`v561_confirmed_faq_catalog {request:{action:'read'}}`（`published_revision`、`has_draft`、`entries`）与 `v561_faq_preview {question}`（`{outcome, rule, revision, answer}`）。因此本轮**不新增命令、不改 Rust 源码、契约、权限与 OpenSpec**，按以下口径落地：

- 「智能体 → 自主直播策略」右列新增「策略试验台」与「已应用规则」两张卡：只读展示已应用规则快照，并对单条模拟评论给出只读预判（知识问答命中 + 当前互动模式走向）；不提交任务、不写入回复队列、不修改场次。
- 互动规则页签的两个表单（`ConversationSettings` 评论互动、`GiftThanksSettings` 互动致谢）增加**保存前**字段级差异预览（旧 → 新），草稿回到基线即自动隐藏。
- 明确边界：这是「只读试验台 + 保存前差异预览」，**不是**运行中修订对比或「试算后生效点」——后端没有修订/生效点契约，界面不伪造这类能力。

## 2. 设计

- `apps/workbench-desktop/ui/night/policy-trial-model.ts`（纯逻辑，无 React/native 导入，347 行）：
  - 类型：`ConversationMode`（`business`/`chat`/`mixed`）、`TrialPrefs`、`TrialGift`、`TrialFlags`、`TrialModel`、`TrialFaq`、`TrialSnapshot`、`FaqPreview`、`TrialVerdict {text, route, answer, tone}`、`Row`、`FieldChange`。
  - 常量：`MODE_LABELS`、`DEFAULT_REFUSAL`、`DEFAULT_PREFS`、`DEFAULT_GIFT`（与后端 `ConversationPreferences`、`v561_gift_thanks::Policy` 默认值一致；`speak_refusal` 默认 `true`）。
  - 函数：`normalizePrefs`/`normalizeGift`（缺省与类型容错）、`buildSnapshot(status, model, catalog)`、`appliedRows(snapshot)`（13 行，见 §3）、`trialVerdict(preview, snapshot)`、`diffPrefs(before, after)`、`splitGiftLabels(labels)`、`diffGift(before, beforeLabels, after, afterLabels)`。
- `apps/workbench-desktop/ui/night/policy-trial.tsx`（`PolicyTrial`，128 行）：
  - 挂载或点击「刷新」时经 `Promise.all` 读取三条既有只读命令（`v561_live_inbox {action:'status'}`、`v561_semantic_settings {request:{action:'read'}}`、`v561_confirmed_faq_catalog {request:{action:'read'}}`）得到快照；「测试已应用规则」调用 `v561_faq_preview {question}` 并把结果交给 `trialVerdict`。
  - 结果块 `role="status" aria-label="策略试算结果"` 列出「模拟评论 / 知识问答预判 / 模式走向 / 候选答案（仅命中时）/ 只读声明」；错误用 `role="alert"`，错误文案沿用 `core.tsx` 词表。
  - 读取健壮性：每次 invoke 8 秒超时，超时或 `BUSY` 自动等待 400ms 重试一次，仍失败显示「读取已应用规则超时，请点击刷新重试。」；「刷新」在读取中也可点击（重新发起读取并丢弃过期结果）。
  - 只调用上述 4 条只读命令，不调用 `configure_*`、`confirm_faq`、`bridge_start` 或 `'speak'`；浏览器预览不调用原生，显示「策略试验台仅在桌面宿主可用；网页预览不会调用本机规则。」「已应用规则仅在桌面宿主可读取。」。
- `apps/workbench-desktop/ui/night/pages-plan.tsx`：`PolicyPage` 页签内容容器改为两列（左列六个页签原内容，右列试验台 + 「已应用规则」+「当前边界」卡，深链角色与口吻 `go(11)`、技能开关 `go(12)`、运行记录 `go(15)`）；页签切换仍经 `leave()` 守卫。
- `apps/workbench-desktop/ui/night/panels.tsx`：
  - `ConversationSettings`：`const changes = prefs && baseline ? diffPrefs(baseline, prefs) : [];`，在保存按钮前以 `.policy-diff[aria-label="待应用修改"]` 列出「待应用修改 N 项（保存后立即替换本场已应用设置）」与逐项「字段：旧 → 新」，并补说明「保存后立即应用；语音互动中修改主播表达风格会停用智能处理并清空最近聊天，需重新开启智能处理。」。
  - `GiftThanksSettings`：`const changes = policy && baseline ? diffGift(baseline.policy, baseline.labels, policy, labels) : [];`，同结构差异块，说明「保存后立即应用；若当前有待确认的礼物、进房、关注或点赞致谢预览，该预览会被清除。」。
  - 差异块共用样式 `.policy-diff`（`ui/v561-voice.css` 追加 6 行：深色底、1px 边框、圆角 10px，列表左缩进 18px）。
- 调试记录：
  - 首次 `build-v561-voice` 报 `TS2345`：`ConversationPreferences` 字段可选，不能直接赋给全字段 `TrialPrefs` → `diffPrefs` 入参放宽为 `Partial<TrialPrefs> | null | undefined` 并在内部先 `normalizePrefs`，重建通过。
  - 双宿主走查出现偶发 `FAIL(applied rules rows 0)`（WebView2 策略页停在「正在读取已应用规则…」，同轮 `policy trial: ok`）：干净数据根首次启动时，首轮快照读取可能排在启动期写之后。处理：`PolicyTrial` 加 8 秒超时 + 超时/`BUSY` 重试一次、读取中允许点「刷新」；`check-v561-pages.mjs` 就绪等待由 6 秒放宽到 16 秒，并在卡片出现 `role="alert"` 时点一次刷新。重编 exe 后复跑 32/32 干净。

## 3. 字段口径（全部来自本机只读状态）

「已应用规则」13 行：

| 行 | 取值 |
| --- | --- |
| 互动模式 | `business`→业务问答（只回答已发布 FAQ）；`chat`→闲聊（不使用 FAQ，由文本模型回复）；`mixed`→混合（先查 FAQ，未命中交文本模型） |
| 回复风格 / 回复规则 | `persona` / `rules` 去空白，空显示「未设置」 |
| 出口屏蔽词 | `blocked_words`：`0 个`，或 `N 个：前 3 个…` |
| 回复字数上限 | `max_reply_chars`：未设置显示「未设置（默认 96 字）」（后端 `REPLY_CHARS_HARD_LIMIT=96`，范围 16..=96） |
| 拒答文案 | 自定义文案或「默认：这个话题不方便回应，我们聊点别的。」（`DEFAULT_REFUSAL`）· `speak_refusal` 对应「可播报 / 不播报」 |
| 跨场记住送礼互动 | `remember_gifters`：已开启（保留 30 天，最多 256 位）/ 未开启 |
| 文本模型 | `active` 非空为「已激活「名称」（共保存 N 个）」；否则「未配置（未激活模型）」 |
| 已确认 FAQ | `published_revision` 为空时「尚未发布（有未发布草稿）」；有修订为「已发布修订 N · M 条（另有草稿）」 |
| 智能处理 / 自动播报 | `smart_review` / `auto_speak`：已开启 / 未开启 |
| 自动致谢 | 按 `auto_gifts`/`auto_welcome`/`auto_follow`/`auto_like` 列出「礼物、进房、关注、点赞」，全关显示「未开启」 |
| 礼物致谢话术 | 普通 / 重点话术原文 + 重点礼物名单（未指定显示「未指定」） |
| 合并窗口与阈值 | 普通礼物合并窗口、进房、关注合并窗口、点赞阈值与窗口（默认 3 / 3 / 5 秒、20 次 / 20 秒） |

知识问答预判与模式走向（`trialVerdict`）：

| `v561_faq_preview.outcome` | 知识问答预判（附 `（FAQ 修订 N）`） | 业务问答 | 闲聊 | 混合 |
| --- | --- | --- | --- | --- |
| `answer`（`rule != same_participant_topic`） | 命中已确认 FAQ，可回答（绿） | 直接使用已发布 FAQ 回答 | 闲聊不使用 FAQ；+ 模型文案 | 先命中 FAQ，直接回答，不再调用文本模型 |
| `answer`（`rule == same_participant_topic`） | 沿用同一参与者的追问主题，可回答（绿） | 同上 | 同上 | 同上 |
| `clarify`（`topic_required`） | 需要先澄清所指对象（未命中单条 FAQ）（琥珀） | 不会转文本模型，需人工补充说明 | 同上 | FAQ 需先澄清，本次不会转文本模型 |
| `handoff`（`no_confirmed_match`） | 无已确认 FAQ 匹配（粉） | 只回答已发布 FAQ；未命中不会回答 | 同上 | 未命中 FAQ 时交由文本模型；+ 模型文案 |
| 其他 | 未识别的预判结果（原值）（粉） | 同 `handoff` | — | 同 `handoff` |

模型文案：已激活为「已激活文本模型「名称」，按回复风格与回复规则处理。」，未配置为「当前文本模型未配置，不会生成回复。」。候选答案只在 `answer` 时显示 `preview.answer`。

差异预览口径：只列发生变化（归一化后 `!==`）的字段；文本空值显示「（未设置）」，拒答文案空显示「（默认拒答文案）」，字数上限为空显示「默认 96 字」；重点礼物名单按 `、，,\n` 拆分、去空、去重。差异项为 0 时整块不渲染。

## 4. 验证

- 新增 `tests/v561/policy-trial-ui.test.cjs` 7 项：空数据根默认规则行（无模型/无 FAQ、`speak_refusal=true`、3/3/5/20 次/20 秒）；活动快照全部偏好/礼物/模型/FAQ 拼接；`trialVerdict` 三种 outcome × 三种 mode 与模型已配/未配组合；`normalizePrefs`/`normalizeGift` 容错；`diffPrefs` 列改动字段、未改返回空；`diffGift` 重点礼物去重归一、相同返回空；结构约束（`policy-trial.tsx` 仅 4 条只读命令、动作仅 `status`/`read`、含「不提交任务」「仅在桌面宿主可用」、无写命令或 `'speak'`；`pages-plan.tsx` 导入并渲染 `<PolicyTrial />` 与「当前边界」；`panels.tsx` 使用 `diffPrefs(baseline, prefs)`、`diffGift(baseline.policy, baseline.labels, policy, labels)` 与「待应用修改」「保存后立即应用」）。
- `NAI_CONTRACT_PYTHON=… CARGO_TARGET_DIR=target-windows/build node --test tests/v561/*.test.cjs`：**31 passed / 0 failed**（原 24 + 新 7）。
- `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-trial4`：
  - `pages: 32/32 clean; hosts=browser:completed,webview2:completed`，两宿主运行期异常 0；浏览器策略页断言离线说明「策略试验台仅在桌面宿主可用」「已应用规则仅在桌面宿主可读取」，WebView2 策略页断言 `#policy-trial-query`、两张卡与「已应用规则」不少于 8 行（实际 13 行）。
  - WebView2 `policy trial: ok`：`draftSaved / published`（经知识库真实 UI 添加「这款商品多少钱？」→「我们这款商品 99 元。」、保存草稿、发布 FAQ、等到「当前发布版本 1」）、`appliedOk`（快照含「混合（先查 FAQ，未命中交文本模型）」「已发布修订 1 · 1 条」「未配置（未激活模型）」）、`hitOk`（命中预判 + 「混合模式：先命中 FAQ，直接回答，不再调用文本模型。」+ 「候选答案：我们这款商品 99 元。」）、`missOk`（「无已确认 FAQ 匹配（FAQ 修订 1）」+ 「混合模式：未命中 FAQ 时交由文本模型；当前文本模型未配置，不会生成回复。」且无候选答案）、`noTaskSubmitted`（预判前后 `v561_live_inbox status` 均为 `review===null`、`comments` 空、`queued_reviews` 为 0）、`diffOk / diffShown / diffCleared`（互动规则改 `#gift-ordinary-text` 追加「！」出现「待应用修改 1 项（保存后立即替换本场已应用设置）：普通礼物话术：谢谢{昵称}送来的{礼物}！ → 谢谢{昵称}送来的{礼物}！！」，还原后差异块消失）；截图 `policy-trial.png`。
  - 回归：`unsaved-leave guard: ok`、`request ledger: ok`、`skills state: ok` 均保持通过。
- 双宿主视口复测 **36/36**（`target-windows/tmp/v61-night-ui-both8/`，browser 18 + webview2 18，溢出/越界/遮挡/异常 0，两宿主 completed）。
- 门控：`build-v561-voice` 69 模块（`v561-voice-DU1ZskaP.js` 422.09 kB、`v561-voice-BklxcFPI.css` 40.06 kB）；重编 exe `cargo build --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` 20.16s（注：从仓库根用 `--bin` 会报「no bin target」，须带 `--manifest-path` 或进入包目录）；`workbench-frontend` 通过；clippy `-D warnings` 通过（11.62s）；桌面串行 **165 passed / 0 failed / 6 ignored**（19.76s）；schema **35 能力（3 frozen / 32 draft）/ 327 消息** 无漂移；`check --secrets` **4049 文件 0 诊断**；OpenSpec **205 passed / 0 failed**；`check-v561-registry` 34 ACC **2 passed / 1 blocked / 31 pending** 未改；`git diff --check` CLEAN。
- 未改 Rust 源码、命令注册与权限清单、OpenSpec 规格、`tests/v561/registry.yaml`、`core.tsx`。

## 5. 遗留与下一步

- 走查登记的非真机缺口只剩 **真实设备电平契约**（波形/电平需接入设备聚合值与契约字段，当前仍为 `aria-hidden` 装饰且不宣称真实）。
- 策略试算已以「只读试验台 + 保存前字段级差异预览」闭环；但 **运行中修订对比 / 生效点 / 独立试算→应用接口** 仍无后端契约——若产品要求「先试算再作为修订保存、或对比运行中修订与草稿」，需先立契约与命令，界面未伪造此类能力。
- 操作员真机证据项未动（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）；34 ACC 与各实施包状态不变。

## 6. 提交与 CI

- 提交 `21a87d8 feat(v61): add policy trial bench and pre-save diff preview`（11 文件 +965 −42：新增 `policy-trial-model.ts`、`policy-trial.tsx`、`tests/v561/policy-trial-ui.test.cjs` 与本报告，修改 `pages-plan.tsx`、`panels.tsx`、`v561-voice.css`、`check-v561-pages.mjs`、走查/runbook/计划）已推送 `60d193b..21a87d8`。
- CI run `52052515382` 双平台 `completed/success`：Ubuntu `03:46:08Z→03:54:32Z`、Windows `03:46:09Z→04:12:16Z`，各 22 步 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `03:47:23Z→03:53:33Z`、Windows `03:47:50Z→04:03:18Z`），`head_sha` 为 `21a87d8417fb521b7492723af42b54f36f551e65`。观测窗口 `03:46:23Z→04:19:29Z`（稀疏轮询 4 分钟；`04:14:37Z` 一次匿名 API 配额提示不据此判态，`04:18:39Z` 读到完成态）。
