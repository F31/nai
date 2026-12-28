# 2026-12-28 V6.1 夜航工作台闭合第一批（导航深链 / AI 创作闸门 / 无人值守视图 / 内容库确认与引导）

围绕夜航工作台「按钮—命令—反馈」缺口分析给出的三批建议，本轮执行**第一批 1–4 项（纯前端闭合，不碰宿主、不改契约与权限）**：导航深链补页签落点、AI 创作（故事技能）面板补实时闸门与 `datetime-local` 投票截止、无人值守面板补全 `SafetyView` 字段与 1 秒轮询与待决例外倒计时、内容库面板补撤权二次确认与过期时间选择器并在直播台给出「内容库开播」禁用原因与去向引导。只改前端 TS/TSX 并新增 1 个纯函数模型与 1 个单测；**未改任何 Rust 代码、命令名、权限清单、protobuf 契约、`tests/v561/registry.yaml` 与 34 项 ACC**。

## 1. 本轮结果

- 新增 `apps/workbench-desktop/ui/night/studio-model.ts`（173 行，纯 TS、无 React/native 依赖）：`libraryBeginState`（内容库开播禁用原因）、`libraryNextStep`（清未知/重新授权引导）、`storyGates`（投票窗口/身份/失败归类的按钮闸门与剩余秒数）、`pendingExceptionRemaining`、`datetimeLocalToMs` / `msToDatetimeLocal` / `formatDateTime`。
- 改 9 个前端文件（`+299 −78`）：`nav.tsx`、`shell.tsx`、`pages-plan.tsx`、`pages-ops.tsx`、`skills.tsx`、`skills-model.ts`、`live.tsx`、`panels.tsx`、`core.tsx`。
- 新增 `tests/v561/studio-closure-ui.test.cjs`（183 行，6 项）：`node --test` 60/60（54 → 60）。
- 构建：`tsc --noEmit` 0 错、`node scripts/workbench-frontend.mjs` 通过、`node scripts/build-v561-voice.mjs` 通过（`target-windows/v561-voice-ui/v561-voice.html` + `v561-voice-CyGKbdtN.js` 466.22 kB / `v561-voice-CT3tAG2A.css` 41.20 kB）。
- 走查：双宿主 16 页 **32/32 clean**（browser 16/16、WebView2 16/16，`runtime exceptions: 0`，WebView2 多场景 `unsaved-leave guard`/`request ledger`/`skills state`/`policy trial`/`persona trial` 全 `ok`）；视口双宿主 **36/36 通过**（browser 18 + WebView2 18，溢出/横向越界/遮挡/异常均 0）；浏览器深链探针 `ok: true`（5 个入口落点 + 裸导航回落默认页签 + 内容库 `datetime-local`）。

## 2. 执行条件与命令

- 仓库 `/e/projects/nai`，`HEAD=07171e6`（工作树含本轮 9 改 2 新，未提交）；Node v22.23.4；WebView2 `Edg/159.0.4402.78`。
- 命令：
  - `node --test tests/v561/studio-closure-ui.test.cjs`
  - `node apps/workbench-desktop/node_modules/typescript/bin/tsc --noEmit -p apps/workbench-desktop/tsconfig.json`
  - `node scripts/workbench-frontend.mjs`
  - `node scripts/build-v561-voice.mjs`
  - `node scripts/check-v561-pages.mjs --host browser --out target-windows/tmp/v61-pages-closure`
  - `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host webview2 --exe target-windows/build/debug/nai-v561-voice-workbench.exe --out target-windows/tmp/v61-pages-closure-wv`
  - `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out target-windows/tmp/v61-p8-viewports-closure`
  - 临时探针（不入库）`node target-windows/tmp/probe-closure-browser.mjs` → `target-windows/tmp/probe-closure-browser/probe.json`
- 证据目录（不入库）：`target-windows/tmp/v61-pages-closure/`、`target-windows/tmp/v61-pages-closure-wv/`（+ `v61-pages-closure-wv.log`）、`target-windows/tmp/v61-p8-viewports-closure/`（`results.json` + 36 张 PNG + 日志）、`target-windows/tmp/p3-closure-gates.sh`/`.log`、`target-windows/tmp/probe-closure-browser/`。

## 3. 逐项改动

### 3.1 导航深链（`nav.tsx` / `shell.tsx` / `pages-*` / `skills*`）

- `NavContext` 由 `(page:number)=>void` 扩为 `(page:number, tab?:string)=>void`；新增 `export type PageFocus = {tab:string; seq:number}`，`shell.tsx` 以 `focusSeq` 生成递增 `seq`，`pageBody(page, focus)` 把 `focus` 传给 `PolicyPage`（页 3）与 `ModelsPage`（页 9）。
- 两页由 `focus.tab` 初始化页签并用 `useEffect(..., [focus?.seq])` 响应重复深链（同一页再次带页签跳转也会切换）；只接受该页白名单页签值，非法值回落默认（`ModelsPage` 默认 `tts`、`PolicyPage` 默认 `basic`）。裸导航（`tab===undefined`）清空 `focus`，回到默认页签；`leave()` 未保存守卫路径不变。
- 6 个模型配置入口 + 1 个策略入口带页签：`live.tsx` 舞台「数字人」→ `go(9,'video')`；`pages-ops.tsx` 私有彩排「当前形象」、系统设置「视频模型与肖像」→ `go(9,'video')`；`pages-plan.tsx` 直播方案「主持人与声线」、角色与人设标题按钮与「肖像与声音」→ `go(9,'video')`；`skills-model.ts` 的 `unattended` 技能加 `tab:'safety'`，`skills.tsx` 两处 `go(page, tab)` → 自主直播策略「安全与接管」。
- 探针读数（`probe.json`）：`personaPlanDeepLink`/`rehearsalDeepLink`/`liveDeepLink` 均落在「模型配置」页签 `["视频模型"]`；`skillDeepLink` 落在「自主直播策略」页签 `["安全与接管"]`；随后裸导航「设置→模型配置」回到 `["TTS 语音模型"]`。

### 3.2 AI 创作 / 故事技能（`panels.tsx` 的 `StorySkillPanel` + `studio-model.ts` 的 `storyGates`）

- 投票截止时间由文本输入改为 `<input id="story-closes" type="datetime-local">`，初值 = 当前时间 + 60 秒（`msToDatetimeLocal`），并提供「设为 60 秒后」按钮；提交前经 `datetimeLocalToMs` 解析，非法格式直接拒绝（不传 `NaN`/空值给宿主）。
- 新增 1 秒 `setInterval` 驱动 `now`，`storyGates(view, now, closesAtMs, identity)` 给出：
  - 「开启投票轮」：无活跃分支→「请先建立主题与活跃分支。」；截止为空→「请先选择有效的投票截止时间。」；`closesAtMs <= now`→「投票截止时间必须晚于当前时间。」（与宿主 `STORY_VOTE_WINDOW_INVALID` 对齐）。
  - 「截止结算」：`vote_closes_at_ms === null`→「当前没有进行中的投票轮。」；`now < closes`→「投票尚未截止（剩余 N 秒）。」（与宿主 `STORY_VOTE_OPEN` 对齐）。
  - 「投此分支」：无投票轮→「请先开启投票轮。」；已截止→「本轮投票已截止，请先结算。」；平台/房间/UID 任一为空→「平台、房间与可靠 UID 齐备才可计票。」（与宿主 `STORY_VOTE_IDENTITY_MISSING`/`STORY_VOTE_CLOSED` 对齐）。
  - 「额度耗尽时转授权备用」/「生成失败时有界收尾」：仅当 `view.last_failure` 为 `STORY_QUOTA_EXHAUSTED`/`STORY_GENERATION_FAILED` 时可用，否则分别提示「仅当上次生成因额度耗尽结束时可用。」「仅当上次生成因生成失败结束时可用。」（与宿主 `STORY_FAILURE_UNCLASSIFIED` 的允许原因集对齐）。
- 每个禁用按钮带 `title` 原因；投票区实时提示（无轮/已截止/进行中剩余秒数）；`last_failure` 用 `storyStatus` 中文映射（17 个 `STORY_*` 码）并显示「上次失败：…」；`core.tsx` 追加 72 条错误码中文（`NARRATIVE_*`/`STORY_*`/`SAFETY_*`，已存在码不重复）。
- **未新增「提交已播」按钮（与原建议 2 的差异）**：只读核对宿主 `v561_voice_workbench.rs::advance_narration → commit_story_receipt`，故事段落在设备 `Complete` 回执后由宿主逐句**自动** `commit_played`（P4 真机脚本已证「Complete receipts auto-commit one history entry per played sentence」）。手工按钮既冗余又会造成重复 `history` 条目，故改为在面板写明「已提交句由故事段设备完播回执逐句自动提交；被拒绝或未完整播出的句子不会计入，无需手工补记」。

### 3.3 无人值守视图（`panels.tsx` 的 `UnattendedSafetyPanel`）

- `SafetyView` 由最小字段补全为宿主完整视图：`schema_version`、`policy{media_lease_ms,fault_grace_ms,human_exception_timeout_ms,call_cap,on_timeout,on_budget_exhausted,batch_authorized}`、`started_at_ms`、`preflight{checked_at_ms,passed,blocked}`、`pending_exception{opened_at_ms,deadline_at_ms}`、`last_outcome`、`calls[]` 等。
- 新增 1 秒轮询：`setNow(Date.now())` 并调用 `v561_unattended_safety {action:'status'}` 刷新视图；`busyRef` 防止与手动操作重叠、组件卸载后停止；轮询失败不弹错（沿用上次视图）。`applySafety` 更新视图时保留 `call_id`。
- 界面补全：场次/开始时间/当前故障/最近出口；策略行（租约、故障宽限、人工例外超时、超时出口、预算耗尽出口）；待决人工例外 `role="alert"` 行（发起时间 · 截止时间 · 剩余 N 秒 / 已到期，点击「推进时钟」结算出口），待决期间禁用「发起人工例外」并说明原因；预检逐项中文（`clock` 时间有效、`route` 路线就绪、`authorized` 已授权、`content` 内容可用、`call-cap` 调用余量）与阻断项（中文 + 原始码，`role="alert"`）；调用记录 `<details>` 折叠（摘要随调用数变化）；硬截止/租约/静音用 `formatDateTime` 显示。

### 3.4 内容库与开播反馈（`panels.tsx` 的 `NarrativeLibraryPanel`、`live.tsx`、`studio-model.ts`）

- 撤权二次确认：点击「撤权移除」先弹 `Modal`「确认撤权移除」，列出将撤权的目录 `<code>path</code>` 并说明后果（授权目录立即退出选材索引，不删原文件；若正在讲述其中内容，当前句完播后报 `NARRATIVE_UNAUTHORIZED`，播放位置标为未知，需重新授权并清除未知位置才能继续）；仅「确认撤权」（`className="danger"`）才调 `remove-reference`，成功才关闭；提交中不关闭。
- 授权截止改 `datetime-local`（`#narrative-until`，标签「授权截止时间（可选，留空为长期有效）」），非法格式本地拒绝并提示「授权截止时间格式无效，请重新选择。」；引用行显示 `· 长期有效` 或 `· 授权至 <YYYY-MM-DD HH:mm:ss>` 及状态中文；`narrativeStatus` 扩为四码中文（含「目录失效，请重定位或重新授权」「授权已撤权或过期」）。
- 引导（`libraryNextStep`）：未知位置→引导「先核对断点后清除未知位置 → 确认授权目录仍有效（失效则重新添加并复检）→ 回到直播台重新开播」，并提供「填写授权目录」「前往直播工作台」链接按钮；清除未知后若无可复用目录/条目→提示重新添加授权目录并「复检并重建索引」；仍有可用条目→提示可回直播台重新「内容库开播」。
- 直播台（`live.tsx`）「内容库开播」：只读 `v561_narrative_library list`，按 `libraryBeginState`（当前场次运行中 / 列表加载失败 / 播放位置未知 / 存在失效或过期引用 / 尚未授权目录 / 授权目录无条目）给出禁用与 `title` 原因，并在导演栏显示 `role="status"` 原因行；需要去内容库处理时附「前往内容库」链接。

## 4. 测试与走查读数

| 检查 | 结果 |
| --- | --- |
| `node --test tests/v561/studio-closure-ui.test.cjs` | **6 passed / 0 failed**（1.75s）：`datetime-local` 本地时间解析/格式化与非法输入拒绝；内容库开播 6 种阻断条件的禁用与原因；清未知/重新授权/可重开三态引导；故事闸门（窗口/身份/失败归类/剩余秒数）；待决例外剩余秒数下限 0；技能深链 `tab` |
| `tsc --noEmit`（`apps/workbench-desktop`） | 0 错 |
| `node scripts/workbench-frontend.mjs` | 通过（vite 5.64s） |
| `node scripts/build-v561-voice.mjs` | 通过（4.70s；`v561-voice-CyGKbdtN.js` 466.22 kB、`v561-voice-CT3tAG2A.css` 41.20 kB） |
| `node --test tests/v561/*.test.cjs` | **60 passed / 0 failed**（13.62s） |
| `check-v561-pages.mjs --host browser` | **16/16 clean**，runtime exceptions 0，Alt+M 未知回执 ok |
| `check-v561-pages.mjs --host webview2` | **16/16 clean**，runtime exceptions 0，`unsaved-leave guard`/`request ledger`/`skills state`/`policy trial`/`persona trial` 全 ok（`pages: 16/16 clean; hosts=webview2:completed`） |
| `check-v561-viewports.mjs --host both` | **36/36 通过**（browser 18 + WebView2 18）：9 视口 × 直播/设置两页，`overflow=0 offscreen=0 occluded=0`，`runtime exceptions: 0`，`Alt+M` 未知回执 ok；`settingsCols` 双列/单列切换与底导按断点正确 |
| 深链探针 `probe-closure-browser.mjs`（临时，不入库） | `ok: true`（见 §3.1 读数） |

## 5. 与建议的对应及差异

- 对应：建议 1（导航深链 4 类入口 + 技能页带页签）、建议 2（AI 创作按 `last_failure`/`vote_round` 收严 + 截止时间改 `datetime-local`）、建议 3（无人值守字段补全 + 待决例外倒计时 + 预检阻断项 + `active_fault` + 1 秒轮询）、建议 4（撤权二次确认 + 截止时间选择器 + 开播禁用原因 + 清未知后引导重新授权）均已落地。
- 差异：建议 2 中的「补『提交已播』按钮」未实现，改为自动提交说明（理由见 §3.2，宿主已逐句自动提交）。这是本轮唯一有意偏离建议之处。
- 未改：宿主 Rust 代码、命令面与权限、`build.rs`/`permissions`、protobuf/OpenSpec、34 项 ACC 与 `tests/v561/registry.yaml`；`live.tsx` 顶栏安全簇与 `session.tsx` 的静音状态仍沿用原实现（P0「恢复自动」需新宿主动作，属第二批待批准项）。
- 仍未做（待用户决定/后续批次）：第二批 5「恢复自动」（宿主加 `LiveSafetyAction::Resume` 或 `v561_live_resume`，UI 以 `v561_live_inbox status` 回填顶栏，需先批准）；第三批 6 记忆中心/复盘证据操作员化、7 方案页脏标记与离开守卫、通知中心、过时文案清理（指南弹层「模拟弹幕、剧情投票与模型任务路由尚未接入本机引擎」与静音 tooltip 等）。

## 6. 验证门控读数

批量脚本 `target-windows/tmp/p3-closure-gates.sh`（注入 `RUSTUP_HOME`、rustup 工具链 PATH、`PROTOC`、`CARGO_TARGET_DIR`、`NAI_CONTRACT_PYTHON`、`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`），2026-12-28 09:10:34Z 起：

| 检查 | 结果 |
| --- | --- |
| 桌面串行 Rust 单测（`--bin nai-v561-voice-workbench -- --test-threads=1`） | 首跑 `LNK1104`（测试 exe 被占用/残留，已知偶发），清残留后重跑 **171 passed / 0 failed / 6 ignored**（21.55s） |
| 桌面 clippy（`--all-targets -- -D warnings`） | 通过（`Finished dev` 13.81s） |
| host `cargo test -p nai-workbench-host --lib` | **21 passed / 0 failed**（0.66s） |
| `node --test tests/v561/*.test.cjs` | **60 passed / 0 failed**（13.62s） |
| `cargo xtask schema --check` | 无漂移（35 capabilities：3 frozen / 32 draft；327 protobuf messages；21 TS 源一致） |
| `cargo xtask check --secrets` | **4095 文件 0 诊断**（较上轮 4092 +3：新增 `studio-model.ts`、`studio-closure-ui.test.cjs` 与本报告） |
| `./node_modules/.bin/openspec validate --all --strict --no-interactive` | **206 passed / 0 failed** |
| `node scripts/check-v561-registry.mjs` | 34 ACC，2 passed / 1 blocked / 31 pending（未改） |
| `git diff --check` | CLEAN |

## 7. 提交与 CI

- 功能/文档提交 `ef83efe`（`feat(workbench-ui): close night studio navigation, story, safety and library buttons`，16 文件 +786 −90）已推送 `07171e6..ef83efe`（40 位 `ef83efe5e3e473a252c8070e305c645ce487a505`）。
- CI run `52264173701`（workflow `V4.3 foundation and preparation drafts`，attempt 1，`created_at=09:15:49Z`）**`completed/success`**（`updated_at=09:51:09Z`）；join 核对 jobs：Ubuntu `09:15:52Z→09:24:55Z`、Windows `09:15:52Z→09:51:08Z`，两个 job 各 **22 步、`BAD []`**，step 12「Workbench engineering scope」双平台 success（Ubuntu `09:17:21Z→09:23:49Z` / Windows `09:17:56Z→09:38:51Z`）。稀疏观测（`p3-closure-ci-poll.sh`）：`09:19:56Z` 首见 `in_progress`，`09:23:59/09:28:03/09:32:06/09:36:09/09:48:18Z` 为 `in_progress`，`09:40:13/09:44:15Z` 两次匿名配额提示不判态，`09:52:21Z` 读到 `completed/success`。
- 本回填为 docs-only 提交，与功能提交分开陈述；回填提交的 CI 观测见回填后的记录（不宣称完成态）。
