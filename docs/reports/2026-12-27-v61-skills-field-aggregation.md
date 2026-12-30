# 2026-12-27 V6.1 技能管理字段聚合（只读运行态）

## 1. 范围与结论

补齐 [P0 1.1 走查记录](2026-12-27-v61-p8-1-1-walkthrough.md) §2 与 §7 登记的缺口「技能管理只有 7 行索引，未逐项展示输入、权限、成本、依赖和停用原因」。

「智能体 → 技能管理」现由两层组成：顶部「技能运行态」卡（读取时点、可用/受限/读取失败计数、刷新）与 7 张技能卡（观众问答、实时互动、授权内容库、故事创作、七域记忆、无人值守、复盘证据），每张卡列出 **输入 / 权限 / 成本 / 依赖 / 停用原因** 五项并附「前往配置」深链。所有动态值来自既有只读状态命令的实时快照，未新增 Tauri 命令、未改 Rust 源码、命令契约、权限清单与 OpenSpec 规格；页面不提供任何技能开关，也没有把原型 `allowQa/allowIdle/allowTopic/allowStory/allowVote/allowSocial` 做成假控件（这些偏好字段在后端并不存在）。

## 2. 设计

- `apps/workbench-desktop/ui/night/skills-model.ts`（纯逻辑，无 React/native 依赖，可单测）：
  - `SKILL_ORDER` / `SKILL_META`：7 个技能的展示名、归属页、静态说明与基线权限/成本/依赖文案（用于读取失败时仍能说明该技能的契约边界）。
  - 快照类型按各后端 `Serialize` 形状取最小字段：`FaqSnapshot`、`InboxSnapshot`、`LibrarySnapshot`、`StorySnapshot`、`MemorySnapshot`、`SafetySnapshot`、`EvidenceSnapshot`。
  - `buildSkills(raw)` 按固定顺序返回 `SkillRow`：`state`（`ready`/`blocked`/`error`/`pending`）、`stateText`（可用/受限/读取失败/未读取）、`tone`、`input`、`permission`、`cost`、`dependency`、`blocked`；`skillCounts(rows)` 汇总计数。
  - 停用原因完全由本机快照推导（见 §3）；`errors[key]` 单独成行，输入显示「未读取」、停用原因显示错误文案，不猜测状态。
- `apps/workbench-desktop/ui/night/skills.tsx`：`SkillsPage`。
  - 桌面宿主挂载后按固定顺序（避免并发争用 `Live` 状态锁）依次调用 7 条既有只读命令，`刷新` 重新读取；读取中显示状态文案，组件卸载/重读时丢弃过期结果。
  - 快照字段映射：`qa → v561_confirmed_faq_catalog {action:'read'}`、`inbox → v561_live_inbox {action:'status'}`、`library → v561_narrative_library {action:'list'}`、`story → v561_story_skill {action:'status'}`、`memory → v561_memory {action:'status'}`、`safety → v561_unattended_safety {action:'status'}`、`evidence → v561_session_evidence {action:'status'}`（取 `view`）。
  - 浏览器预览（无 `__TAURI__`）不调用原生，只显示离线说明「技能运行态仅在桌面宿主可读取；网页预览只显示技能索引。」与原技能索引列表（保留应急停止与输出检查「始终启用」）。
  - 页头固定声明「模型不能自行授权或扩大技能权限，开关与授权只在对应页面由操作员显式完成」；页尾说明停用原因只展示本机状态推导出的阻断项，不提供第二份开关。
- `apps/workbench-desktop/ui/night/pages-plan.tsx` 移除旧 `SKILL_ROWS`/`SkillsPage`；`shell.tsx` 改为从 `./skills` 导入 `SkillsPage`。`core.tsx` 未改（沿用既有 `BUSY`/`FAQ_*` 等错误文案）。
- 调试记录：首轮 WebView2 场景暴露 `实时互动`、`无人值守` 两卡停在「未读取」——组件把命令结果写到 `raw.interact`/`raw.unattended`，而模型读取 `raw.inbox`/`raw.safety`；为 `SOURCES` 增加独立 `field` 映射并在单测加结构断言防回归，复跑 `skills.ok:true`。

## 3. 字段口径（全部来自本机状态）

| 技能 | 输入 | 停用原因（按优先级） | 成本 |
| --- | --- | --- | --- |
| 观众问答 | FAQ 条数、发布修订、是否有未发布草稿 | 尚未发布已确认 FAQ → 已确认 FAQ 为空 | 问答调用文本模型，按场次记入逐请求台账 |
| 实时互动 | 桥地址、房间名/是否直播中、收件是否启动、连接/重连中/未连接、互动模式、待审数 | 已静音 → 已接管 → 弹幕收件未启动 → 弹幕桥重连中 → 弹幕桥未连接；权限行动态列出生效的自动动作（自动播报/致谢/欢迎/关注/点赞，全关显示「全部关闭」） | 播报经主线许可，调用记入逐请求台账 |
| 授权内容库 | 授权目录数、可讲条目、本轮剩余、续讲断点（待确认/未知标记） | 未授权任何内容目录 → N 个授权目录失效或已过期 → 授权目录内没有可讲内容 | 本机索引与选材，不产生模型费用 |
| 故事创作 | 主题、分支数、已提交句、上次失败码 | 文本模型未授权 → 主线许可占用或已静音 | 按段落调用文本模型；额度或预算耗尽转备用或收尾 |
| 七域记忆 | 域数、条目数、墓碑数、历史长度、续讲游标有无、预取 epoch | 恒可用（无阻断项显示「无」） | 本机数据根存储，不产生模型费用 |
| 无人值守 | 会话 ID、生命周期、输出状态、恢复状态 | 未开始无人值守会话 → 会话已结束不能沿用原许可 → 已达硬截止输出保持静音 → 静音后需重检并显式武装 → 输出未武装（保持静音）；权限行动态标注输出是否已显式武装、是否授权批量调用；成本为 `调用 N/上限 · 失败 N · 费用未知 N` | 按调用上限计次 |
| 复盘证据 | 场次 ID、事件数、可追踪请求数（无场次显示「尚无场次台账」） | 尚未开始场次台账 | 记录每次调用完成/失败/费用；台账本身不产生费用 |

## 4. 验证

- 新增 `tests/v561/skills-model-ui.test.cjs` 4 项：空数据根的 7 行状态与原因、活动快照的输入/权限/成本/依赖与各阻断分支（静音/接管/重连中/未连接、目录失效/空内容、未授权模型/许可占用、输出静音/需重检/已结束/硬截止）、错误与缺失快照（`error`/`pending` 不造状态）、结构约束（shell 导入、旧实现移除、仅 7 条只读命令且动作仅 `read/status/list`、快照字段映射 `qa/inbox/library/story/memory/safety/evidence`）。
- `NAI_CONTRACT_PYTHON=… CARGO_TARGET_DIR=target-windows/build node --test tests/v561/*.test.cjs`：**24 passed / 0 failed**（原 20 + 新 4）。
- `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-skills2`：
  - `pages: 32/32 clean; hosts=browser:completed,webview2:completed`，两宿主运行期异常 0；浏览器技能页断言离线说明，WebView2 技能页断言 7 张卡与页尾说明。
  - WebView2 `skills state: ok`：页面循环时（尚无场次）7 卡 `可用 1 / 受限 6`，观众问答「尚未发布已确认 FAQ」、实时互动「弹幕收件未启动」、授权内容库「未授权任何内容目录」、故事创作「文本模型未授权」、七域记忆「可用/停用原因 无」、无人值守「未开始无人值守会话」、复盘证据「尚未开始场次台账」；台账场景开始场次 `night-ledger-1` 后再入技能页并刷新：`可用 2 / 受限 5`，复盘证据卡输入显示「场次 night-ledger-1」，7 卡均含五项字段且卡内 0 个输入/开关控件（无假开关），截图 `skills-state.png`。
  - 回归：`unsaved-leave guard: ok`、`request ledger: ok` 均保持通过。
- 双宿主视口复测 **36/36**（`target-windows/tmp/v61-night-ui-both6/`，hosts `browser:completed,webview2:completed`，溢出/越界/遮挡/异常 0）。
- 门控：`build-v561-voice` 66 模块（`v561-voice-Dt35hfrp.js`）；重编 exe 后跑 WebView2（25.83s / 30.55s 两次内嵌重建）；`workbench-frontend` 通过；clippy 通过（13.63s）；桌面串行 **165 passed / 0 failed / 6 ignored**；schema **35 能力 / 327 消息** 无漂移；secrets **4045 文件 0 诊断**；OpenSpec **205 passed / 0 failed**；`check-v561-registry` 34 ACC **2 passed / 1 blocked / 31 pending** 未改；`git diff --check` CLEAN。

## 5. 遗留与下一步

- 走查登记的非真机缺口剩两项：**真实设备电平契约**（需设备聚合值来源）、**策略试算/差异预览界面**（需后端修订/试算契约，当前无对应命令）。技能管理字段已闭环。
- 操作员真机证据项未动（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）；34 ACC 与各实施包状态不变。

## 6. 提交与 CI

- 提交 `05b33f8 feat(v61): show real skill run state on skills page`（10 文件 +756 −38：新增 `skills-model.ts`、`skills.tsx`、`tests/v561/skills-model-ui.test.cjs` 与本报告，修改 `pages-plan.tsx`、`shell.tsx`、`check-v561-pages.mjs`、走查/runbook/计划）已推送 `eef6666..05b33f8`。
- CI run `52043556431` 双平台 `completed/success`：Ubuntu `02:19:57Z→02:30:58Z`、Windows `02:19:57Z→02:54:20Z`，各 22 步 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `02:21:18Z→02:29:35Z`、Windows `02:21:58Z→02:42:33Z`），`head_sha` 为 `05b33f8f88a5346ecd5f5eaab1506b8ae3cc78f0`。观测窗口 `02:19:59Z→02:57:21Z`（稀疏轮询 4 分钟；`02:24:09Z` 一次匿名 API 配额提示不据此判态）。
