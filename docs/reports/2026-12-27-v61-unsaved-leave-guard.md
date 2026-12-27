# 2026-12-27 V6.1 夜航外壳统一未保存离开守卫

## 1. 范围与结论

补齐 `openspec/changes/implement-v61-night-studio/specs/workbench-navigation/spec.md` 的场景「未保存离开」：编辑中跨页面跳转时，允许**保存并离开 / 放弃并离开 / 取消**；取消保留全部草稿与焦点；保存失败不离开。对应 [P0 1.1 走查记录](2026-12-27-v61-p8-1-1-walkthrough.md) §3、§7 登记的面板级未保存拦截缺口。

实现不改 Rust 源码、契约、权限清单与 OpenSpec 规格；只新增前端草稿注册表、外壳离开拦截与 7 个配置面板的脏状态/保存返回值接线。

## 2. 设计

- `apps/workbench-desktop/ui/night/draft.ts`（纯逻辑，无 React，可单测）：
  - `createDraftHub()` 维护 `Map<symbol, DraftGuard>`，`register` 返回注销函数；`pending()` 只返回当前脏的守卫（`dirty` 可为布尔或取值函数，点击离开时求值）。
  - `savePending(guards)` 按顺序 `await guard.save()`；任一返回 `{ok:false,error}` 或抛错立即停止并返回失败，**不会继续也不导航**。
- `apps/workbench-desktop/ui/night/guard.tsx`：`DraftContext`（草稿 hub）、`LeaveContext`（外壳提供的 `leave(proceed)`）、`useDraftGuard(label, dirty, save)`（组件挂载注册、每次渲染刷新最新 label/dirty/save、卸载注销）与 `useLeave()`（页签切换等页内导航拦截；无 Provider 时直接执行，便于面板在测试中独立渲染）。
- `apps/workbench-desktop/ui/night/shell.tsx`：
  - 所有 `go(next)`（侧栏 rail、logo、返回、组内子导航、页内按钮）经 `leave(proceed)` 拦截；`next === current && !trialing` 只复位滚动不弹窗。
  - `leaving` 弹层复用 `Modal`：标题「未保存的修改」、列出待保存守卫标签、错误区 `role="alert"`、按钮「保存并离开 / 放弃并离开 / 取消」；保存中禁用三个按钮并忽略关闭，保存成功才执行 `proceed()`；取消（含关闭按钮、遮罩、Esc）恢复打开前的 `document.activeElement` 焦点。
- `pages-plan.tsx`（策略六页签）与 `pages-ops.tsx`（模型四页签）的 `Tabs` 切换改为 `leave(() => setTab(next))`，避免切页签卸载面板丢草稿。

## 3. 已接线面板（脏判定与保存语义）

| 面板（页面） | 脏判定（草稿 vs 基线） | 守卫「保存」动作 |
| --- | --- | --- |
| `TtsSettings`（设置 → 模型配置 → TTS） | `{name, draft}` 与基线（读取/切换配置/保存成功后更新）序列化不等 | `v561_tts_settings {action:'save', name, draft}`，返回后端错误文案（空模型/不完整/名称非法均不离开） |
| `SemanticSettings`（模型配置 → LLM） | `name`、`config` 与基线不等，或 API Key 输入被触碰（仅跟踪触碰，不存 state） | `v561_semantic_settings {action:'save', name, original, config, secret}` |
| `ChatConnections`（设置 → 直播平台） | `application`/`channel` 与基线不等；切换平台下拉也经 `useLeave` 拦截 | `v561_chat_config {action:'save', draft}` |
| `DanmakuBridgeSettings`（直播平台） | `address` 与已读取地址不等 | `v561_live_inbox {action:'configure_address', address}` |
| `ConversationSettings`（角色与人设） | `prefs` 与读取/保存成功后的基线不等 | `v561_live_inbox {action:'configure_conversation'}` |
| `GiftThanksSettings`（策略 → 互动规则） | `policy` 或优先级礼物 `labels` 与基线不等 | `v561_live_inbox {action:'configure_gifts'}` |
| `ConfirmedFaqSettings`（内容 → 知识库） | 复用既有 `dirty` 状态（编辑/增删条目置真，读取/保存/发布成功后置假） | `v561_confirmed_faq_catalog {action:'save', expected, entries}` |

各面板保存函数统一返回 `{ok, error?}`：原按钮行为不变（`onClick={() => void apply(...)}`），守卫调用同一路径，因此设置面板的校验与后端错误文案原样透传到弹层错误区。

## 4. 验证与读数

- **单元测试**：新增 `tests/v561/leave-guard-ui.test.cjs`（3 项）覆盖 hub 只列脏守卫与注销、`savePending` 顺序/失败即停/抛错兜底、`useDraftGuard` 活状态注册与卸载清理；`NAI_CONTRACT_PYTHON=... node --test tests/v561/*.test.cjs` → **18 passed / 0 failed**。
- **真实 WebView2 场景**（`scripts/check-v561-pages.mjs` 新增 `runGuardScenario`，干净数据根、`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`、`Edg/159.0.4402.78`，16 页走查后执行）：
  - 初始 TTS「配置名称=audiocpp 默认、模型=cosyvoice3」；键入草稿后点 rail「方案」→ 出现「未保存的修改」且含「语音模型配置」，页面停留「模型配置」、输入值保留；点「取消」→ 弹层关闭、草稿保留、焦点回到原 rail 按钮（`focusRestored:true`）。
  - 脏状态下点「LLM 文本模型」页签 → 同样弹窗，选中页签仍为「TTS 语音模型」；取消后弹层关闭。
  - 清空模型名再离开 → 点「保存并离开」→ 后端返回错误，弹层保持且显示「请核对本机服务地址与模型、音色、语言。」，页面仍为「模型配置」；点「放弃并离开」→ 到达「直播方案」，返回 TTS 后草稿恢复为初始值（`restoredName:"audiocpp 默认"`、`restoredModel:"cosyvoice3"`）。
  - 再输入「夜航守卫验证」→ 离开弹窗「保存并离开」→ 到达「直播方案」；返回模型配置后下拉出现该配置，选中后名称回显「夜航守卫验证」（`persisted:true`）。
  - 结果 `guard.ok:true`（`first.ok:true`、`second.ok:true`），见 `target-windows/tmp/v61-pages-webview2/pages.json`。
- **逐页走查**：`check-v561-pages --host browser` **16/16**（含 `Alt+M` 弹层保持 + 未知回执）、`--host webview2` **16/16**，两宿主异常 0、溢出/遮挡 0、横幅仅已知项；`target-windows/tmp/v61-pages-browser/` 与 `v61-pages-webview2/` 各 21 张截图。
- **视口复测**（重建 exe 重嵌新前端后）：`check-v561-viewports --host both` **36/36**（browser 18 + webview2 18，溢出/越界/遮挡 0、异常 0、`Alt+M` 未知回执通过）→ `target-windows/tmp/v61-night-ui-both4/`。
- **门控**：`node scripts/build-v561-voice.mjs`（62 模块）与 `node scripts/workbench-frontend.mjs` 通过；`cargo clippy --bin nai-v561-voice-workbench --tests -- -D warnings` 通过（10.69s）；桌面串行测试 **165 passed / 0 failed / 6 ignored**；`check-v561-registry.mjs` **34 ACC 2/1/31**（未改 registry）；`git diff --check` CLEAN。本机 `cargo xtask check --profile workbench` 仍停在已知 symlink 特权用例，以 CI 同参为准（本轮未改）。

## 5. 已知边界

- 浏览器预览中表单因 `!native` 整体禁用、无法产生草稿，守卫端到端场景只在真实 WebView2 宿主执行；逻辑层由单元测试覆盖。
- 浏览器标签关闭/刷新（`beforeunload`）不在本场景范围（规格为「编辑中跨页面跳转」）。
- 抽屉/弹窗内草稿（如实时互动「回复规则」抽屉、保存场次表单）沿用各自关闭语义；记忆/无人值守/证据/故事等命令表单是即时动作而非可保存配置草稿，未注册守卫。
- 未接入能力（图片/音频/预录动作、任务分配、直播节奏、策略试算等）保持明示占位，不因本次守卫增加假控件。

## 6. 提交与 CI

- 提交 `1f60be4`（`feat(v61): guard unsaved night-studio drafts on leave and tab switches`，12 文件 +586 −55：`draft.ts`、`guard.tsx`、`shell.tsx`、`pages-plan.tsx`、`pages-ops.tsx`、`panels.tsx`、`scripts/check-v561-pages.mjs`、`tests/v561/leave-guard-ui.test.cjs`、本报告、计划顶部、走查记录 §3/§7、runbook §8）已推送 `28e06e6..1f60be4`，远端 `main` 与本地一致（`1f60be4b8e04…`）。
- CI run `52032998402` 双平台 `completed/success`：40 位 `head_sha=1f60be4b8e040d603e5bcc598877857f8eaaa789` 与本地一致；Ubuntu `00:41:31Z→00:49:33Z`、Windows `00:41:32Z→01:09:00Z`，两 job 各 22 步全绿（`BAD []`），step 12「Workbench engineering scope」双平台 `success`（Ubuntu `00:42:34Z→00:48:34Z`、Windows `00:43:33Z→00:59:39Z`）；run `created_at=2026-12-27T00:41:28Z`、`updated_at=2026-12-27T01:09:01Z`。观测窗口 `00:41:31Z→01:10:40Z`（约 29 分钟，每 4 分钟稀疏轮询，期间无配额缺失），`01:09:51Z` 读到完成态、随后直查 run 与 jobs 确认。
