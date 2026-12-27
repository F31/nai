# 2026-12-27 V6.1 自主直播策略：草稿试算后显式应用为修订

## 1. 范围与结论

补齐 [策略试验台与保存前差异预览](2026-12-27-v61-policy-trial.md) §5 登记的遗留「独立试算→应用接口」：上一版策略试验台只对**已应用**规则做只读预判，没有「先试算草稿、再显式应用」的界面闭环。上一轮已建立修订与旧修订拒绝契约（[运行中修订、生效点与旧修订拒绝](2026-12-27-v61-policy-revision-effect.md)），本轮在该契约上补齐草稿试算与应用：

- **草稿试算**：策略试验台新增「试算草稿」区，草稿只覆盖互动模式（业务问答/闲聊/混合），其余字段沿用当前已应用值；「试算草稿规则」调用既有只读 `v561_faq_preview`，用草稿模式计算模式走向。草稿试算不保存、不改场次（WebView2 实测试算后 `conversation_revision` 不变、已应用模式仍为混合）。
- **显式应用**：只有点击「应用草稿为修订 N」才调用既有 `v561_live_inbox {action:'configure_conversation'}`，携带当前快照的 `revisions.conversation` 作为 `expectedRevision`；成功后本地快照、已应用规则与互动修订立即刷新，反馈「草稿已应用为修订 N。生效点：下一次回复判定起（不中断当前在途播放）。」。
- **旧修订保护**：应用返回 `POLICY_REVISION_STALE` 时重新读取最新快照与修订、保留所选草稿模式并显示既有冲突文案，不覆盖新值；其它错误沿用 `core.tsx` 词表。
- **未改**：`v561_live_inbox` 命令签名与参数（沿用上轮新增的 `expectedRevision`）、Tauri 权限、`schemas/v561/*.proto` 与生成物（`cargo xtask schema --check` 仍 35 能力 / 327 消息无漂移）、OpenSpec 规范与任务勾选、`tests/v561/registry.yaml`（34 ACC 仍 2 passed / 1 blocked / 31 pending）、Rust 源码与桌面串行测例。

## 2. 设计

### 2.1 纯逻辑（`apps/workbench-desktop/ui/night/policy-trial-model.ts`）

- `export modeSummary`（原内部函数）用于展示已应用/草稿模式含义。
- `draftPrefs(snapshot, mode): TrialPrefs`：拷贝当前已应用偏好并只替换 `mode`（`blocked_words` 也复制数组），不修改快照。
- `draftChanged(snapshot, mode): boolean`：快照存在且草稿模式与已应用不同。
- `draftSnapshot(snapshot, mode): TrialSnapshot`：把草稿偏好代入快照，直接复用 `trialVerdict` 得到草稿模式走向，不复制判定逻辑。

### 2.2 界面（`apps/workbench-desktop/ui/night/policy-trial.tsx`、`ui/v561-voice.css`）

- 状态机新增：`draftMode`（未设置时跟随已应用模式）、`draftVerdict`、`applying`、`applyFeedback`、`applyError`；读取刷新时清除试算/应用结果；修改模拟评论清空两种试算结果；切换草稿模式清空草稿试算与应用提示。
- 「试算草稿」区（仅桌面宿主渲染）：`#policy-trial-draft-mode` 选择互动模式；提示行写明「草稿只覆盖互动模式，其余字段沿用当前已应用值；草稿尚未生效」，并列出当前已应用模式与互动修订。
- 两个按钮：「试算草稿规则」只读；`#policy-trial-apply-draft`「应用草稿为修订 N」在草稿与已应用一致时禁用，应用成功后恢复跟随已应用模式。
- 草稿试算结果块 `aria-label="草稿试算结果"` 列出「试算草稿互动模式（当前已应用：…）/ 模拟评论 / 知识问答预判 / 模式走向 / 候选答案（仅命中时）」与「草稿尚未生效：仅为试算，不提交任务、不写入回复队列；点击「应用草稿为修订 …」后才成为已应用规则。」。
- 应用反馈 `aria-label="草稿应用结果"` 与错误 `aria-label="草稿应用错误"`；应用只调用一次 `configure_conversation`，带 `expectedRevision: snapshot.revisions.conversation`；成功用响应中的 `conversation_preferences`/`conversation_revision` 更新快照，使「已应用规则」行与修订说明即时刷新；`POLICY_REVISION_STALE` 时 `readSnapshot()` 重读后保留错误文案与草稿选择。
- 顶部说明改述为：「测试已应用规则」只读；草稿试算不保存；只有点「应用草稿为修订 …」才显式保存为下一修订；预判不提交任务、不播报、不修改场次。
- `ui/v561-voice.css` 追加 `.policy-draft { margin-top: 12px; padding-top: 12px; border-top: 1px solid #31343b; }`。

### 2.3 测试与走查

- `tests/v561/policy-trial-ui.test.cjs` 新增 1 项纯逻辑断言（草稿只覆盖模式、复制不共享数组、不修改快照、`draftChanged`、草稿/已应用走向差异、`modeSummary`），并把结构约束测试改为：仅允许 1 处 `configure_conversation` 且必须携带 `expectedRevision: snapshot.revisions.conversation`，仍禁止 `configure_gifts`/`confirm_faq`/`bridge_start`/`'speak'`，保留「不提交任务」「仅在桌面宿主可用」与表单差异预览断言。
- `scripts/check-v561-pages.mjs` 策略场景新增第 7 步（真实 WebView2 宿主）：输入「退款怎么申请？」→ 草稿模式由已应用「混合」切到「业务问答」→ 点「试算草稿规则」断言草稿块含「试算草稿互动模式：业务问答（当前已应用：混合）」「业务问答模式只回答已发布 FAQ；未命中不会回答。」「草稿尚未生效」且无候选答案；直查 `v561_live_inbox status` 确认试算未应用（互动修订仍 0、模式仍混合）；点「应用草稿为修订 1」等待持久化模式为 `business`、互动修订 1、致谢修订不变（0），断言反馈「草稿已应用为修订 1。生效点：下一次回复判定起（不中断当前在途播放）。」与「已应用规则」显示「业务问答（只回答已发布 FAQ）」「互动修订 1」；再经同一控件把模式改回混合并应用为修订 2，确认事后状态干净。

### 2.4 限界

- 草稿试算仅覆盖互动模式（`persona`/`rules` 不参与 FAQ 预判）；草稿应用只改变模式，其它偏好沿用已应用快照，与「评论互动」表单（在「角色与人设」页）的未保存草稿互不覆盖。
- 礼物/进房/关注/点赞致谢策略没有单条评论试算入口，仍以「互动规则」表单的字段级差异预览与显式保存为准。
- 「生效点」是语义说明（应用后的快照在下一次回复/致谢判定边界被读取，后端不引入延迟调度队列）；在途播放中应用的实际转换仍属操作员真机场次。

## 3. 验证

- **前端单测**：`NAI_CONTRACT_PYTHON=… CARGO_TARGET_DIR=target-windows/build node --test tests/v561/*.test.cjs` → **43 passed / 0 failed**（上一轮 42）。
- **双宿主走查**：`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-draft2` → `pages: 32/32 clean; hosts=browser:completed,webview2:completed`，运行期异常 0；WebView2 `policy trial: ok`：
  - 草稿相关断言全真：`draftOk`、`draftShown`、`draftNotApplied`、`draftApplied`、`draftAppliedShown`、`draftRestored`；`applyLabel` = 「应用草稿为修订 1」；`conversationStart` = 0、`conversationAppliedRevision` = 1、`conversationRestoredRevision` = 2；
  - `draftText` = 「试算草稿互动模式：业务问答（当前已应用：混合）模拟评论：退款怎么申请？知识问答预判：无已确认 FAQ 匹配（FAQ 修订 1）模式走向：业务问答模式只回答已发布 FAQ；未命中不会回答。草稿尚未生效：仅为试算，不提交任务、不写入回复队列；点击「应用草稿为修订 …」后才成为已应用规则。」；
  - `firstApplyText` = 「草稿已应用为修订 1。生效点：下一次回复判定起（不中断当前在途播放）。」；
  - 回归：`appliedOk`、`hitOk`、`missOk`、`noTaskSubmitted`、`diffOk`、`revisionOk`、`staleRejected`、`unversionedRejected`、`restoredRevision`、`restoredText`、`conversationUntouched` 全真；`unsaved-leave guard: ok`、`request ledger: ok`、`skills state: ok`；截图 `target-windows/tmp/v61-pages-draft2/policy-trial.png`。
- **双宿主视口**：`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out target-windows/tmp/v61-night-ui-both12` → **36/36 场景通过**（browser 18 + webview2 18，90/90 断言通过，溢出/越界/遮挡/异常 0）。
- **门控**：`node scripts/build-v561-voice.mjs` 69 模块（css 41.20 kB / js 428.72 kB，`v561-voice-CT3tAG2A.css`/`v561-voice-CjmjPMu5.js`，4.68s）；`cargo build --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` 26.93s；`node scripts/workbench-frontend.mjs` 通过（5.93s）；桌面 clippy `--all-targets -- -D warnings` 通过（12.33s）；`cargo xtask schema --check` **35 capabilities（3 frozen / 32 draft）/ 327 protobuf messages 无漂移**；`cargo xtask check --secrets` **4057 个文件 0 凭据、0 诊断工件**；OpenSpec `validate --all --strict` **205 passed / 0 failed**；`node scripts/check-v561-registry.mjs` **34 ACC 2 passed / 1 blocked / 31 pending 未改**；`git diff --check` CLEAN。未改 Rust 源码，桌面串行 166/0/6 沿用上一轮读数。
- **未验证**：真实直播场次中在途播放/待播候选下「应用草稿为修订」的运行时转换仍是操作员真机场次；本轮证据为纯逻辑单测、界面源码约束测试、真实 WebView2 宿主走查与双宿主视口；不升级任何 ACC。

## 4. 遗留与下一步

- 操作员真机证据项不变（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）；TTS/数字人全链路实机界面截图；有在途播放/候选时的真实场次修订观察；实施包归档；34 ACC 仍 2/1/31。
- 策略页内其余明示占位（直播节奏参数、任务分配、图片/音频/预录动作素材、方案时长/授权/结束条件）仍无对应后端契约，保持说明卡不伪造控件。

## 5. 提交与 CI

- 提交 `5c65fc0`（`feat(v61): trial policy draft before applying it as a revision`，9 文件 +286 −17：界面 `policy-trial-model.ts`/`policy-trial.tsx`/`v561-voice.css`，走查脚本 `scripts/check-v561-pages.mjs`，单测 `tests/v561/policy-trial-ui.test.cjs`，本报告，走查 §2/§4/§7、runbook §8、计划顶部）已推送 `73eeb46..5c65fc0`，远端 `main` 与本地一致（`5c65fc0235ce8213f97bb31f542e9cf98ba52cbd`）。
- CI run `52082517549` 双平台 `completed/success`：40 位 `head_sha=5c65fc0235ce8213f97bb31f542e9cf98ba52cbd` 与本地一致；Ubuntu `08:37:47Z→08:46:42Z`、Windows `08:37:47Z→09:05:31Z`，两 job 各 22 步全绿（`BAD []`），step 12「Workbench engineering scope」双平台 `success`（Ubuntu `08:39:07Z→08:45:35Z`、Windows `08:39:57Z→08:56:11Z`）；run `created_at=2026-12-27T08:37:44Z`、`updated_at=2026-12-27T09:05:32Z`。观测窗口 `08:37:52Z→09:06:13Z`（4 分钟稀疏轮询 8 次），其中 `08:41:54Z`、`08:49:59Z`、`09:02:06Z` 三次匿名 API 配额缺失不据此判态，`09:06:08Z` 读到完成态、随后直查 run 与 jobs 确认。
