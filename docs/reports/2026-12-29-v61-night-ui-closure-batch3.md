# 2026-12-29 V6.1 夜航工作台闭合第三批（记忆/证据操作员化 / 方案页守卫 / 通知中心 / 过时文案）

承接 [第一批](2026-12-28-v61-night-ui-closure-batch1.md) 与 [第二批](2026-12-29-v61-night-ui-closure-batch2.md)，完成剩余第三批 6/7 项与通知中心、文案清理。**纯前端闭合**，未改宿主 Rust 代码、命令名与权限清单、protobuf/OpenSpec、`tests/v561/registry.yaml` 与 34 项 ACC；命令目录 38 条不变，仅补 `local_scene` 与 `live_inbox` 的 `ui` 入口声明（分别新增 `ui/night/pages-plan.tsx`、`ui/night/session.tsx`）。

## 1. 逐项改动

### 1.1 记忆中心 / 复盘证据操作员化
- 新增纯函数模型 `apps/workbench-desktop/ui/night/operator-model.ts`：七域与可用范围中文标签、证据五层与六阶段中文标签、`parseOptionalInt`/`parseRequiredInt`（拒绝 `NaN`/小数/越界整数，不向宿主发送伪数值）、`summarizeMemoryEntries`（按域/逻辑键/版本/范围/身份/过期/内容摘要前 8 条）、`formatEvidenceLayers`。
- `panels-memory.tsx`：主区只保留状态摘要、条目可读列表、「刷新状态」、「按身份检索」「跨场摘要」「清理过期」与预取代次核验；记忆写入/纠错/遗忘/游标提交与 D03 崩溃注入两块收进折叠的「诊断（高级）」区域；所有数字字段入 invokes 前做安全整数守卫。
- `panels-evidence.tsx`：主区置顶「刷新台账」与可读摘要（场次、策略版本、事件数、调用/费用、已确认层、五层中文读数），保留 `#evidence-*` 场次与阶段事件表单；手动调用录入、追踪与脱敏导出收进折叠的「诊断：调用录入与脱敏导出（高级）」；数字字段安全整数守卫。

### 1.2 方案页脏标记与离开守卫
- `pages-plan.tsx` 以讲稿基线 `baseline` 与 `useDraftGuard('直播方案讲稿', ...)` 接入统一离开守卫：页标题显示「讲稿未保存」标记，保存场次卡追加离开提示；离开时由守卫通过 `local_scene {action:'save'}` 保存（失败停留本页）或允许放弃。
- `panels-faq.tsx::SavedScene` 增可选 `onBaseline(script, slot, title)`，保存/读取/开始/复制成功时回写基线与目标 slot/title。

### 1.3 通知中心
- `shell.tsx` 的铃铛弹层由「通知」升级为「通知中心」：仅汇总真实状态（当前状态、静音/接管/自动播报闭锁、待处理本机依赖、错误与安全回执），附「最近操作与回执（N）」列表（`s.logs` 前 12 条真实 Tauri 调用回执）与「查看运行记录」跳转；明确不生成模拟通知。

### 1.4 过时文案清理
- 体验指南弹层由「原型里的模拟弹幕、剧情投票与模型任务路由尚未接入本机引擎」更正为：本机已接入弹幕桥订阅与 HTTP 入站、授权内容库轮播与故事分支投票，按用途的模型任务路由尚未接入；安全键说明补「恢复自动」。

## 2. 验证读数

| 检查 | 结果 |
| --- | --- |
| `tsc --noEmit -p apps/workbench-desktop/tsconfig.json` | 0 错 |
| `node scripts/build-workbench-ui.mjs` | 通过（vite 5.62 s，CSS 29.15 kB / JS 471.71 kB） |
| `node scripts/check-workbench-architecture.mjs` / `node scripts/workbench-commands.mjs --check` | 通过（38/38/38/37，无漂移） |
| `node --test tests/v561/operator-ui.test.cjs` | **4/4** |
| `NAI_CONTRACT_PYTHON=… node --test "tests/v561/*.test.mjs" "tests/v561/*.test.cjs"` | **96/96，0 skip**（较 P9 增 4 项） |
| `cargo test --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench -- --test-threads=1` | **70 passed / 0 failed / 6 ignored**（含第二批 resume 单测） |
| `NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-workbench-pages.mjs --host both` | **32/32 clean**，runtime exceptions 0，unsaved-leave guard / request ledger / skills state / policy trial / persona trial 全 `ok` |
| `NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-workbench-viewports.mjs --host both` | **36/36**（9 视口 × 直播/设置 × 双宿主），overflow/offscreen/occluded 全 0 |
| 临时 WebView2 闭环探针 `target-windows/tmp/probe-closure-b3.mjs`（不入库） | `ok: true`：静音→「恢复自动」按钮出现→点击解除闭锁且提示准确；通知中心含闭锁、日志与运行记录跳转；方案页编辑后显示脏标记并触发「未保存的修改」守卫、取消后停留本页 |
| `corepack pnpm --config.engine-strict=false spec:validate` | **207 passed / 0 failed** |
| `cargo xtask check --secrets` / `node scripts/check-v561-registry.mjs` / `git diff --check` | 4010 文件 0 命中 / 34 ACC 未改 / 0 差异错误 |

本机 `cargo xtask check --profile workbench` 在 `nai-foundation-sqlite::v561::tests::rejects_symlink_escape_when_parent_exists` 因无 symlink 特权（`Os code 1314`）失败，为工程档案 §7 已记录的本地限制，CI unix 分支通过；此前的 23 契约套件、平台矩阵与 `tests/v561` 两条 glob 均已通过。
- 双平台 CI（run `52509155775`，head `9849091`，含第二批 `c2708f1` 与第三批）：ubuntu-24.04 与 windows-latest 的 24 步全 `success`，含 step 12 `Workbench engineering scope`（96 项 V5.6.1 套件 + 23 契约 + 平台矩阵）、step 14/16 Windows 原生宿主与桌面构建冒烟、step 18 凭据扫描。
