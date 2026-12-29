# 2026-12-29 V6.1 读路径写库审计与 CSS 死选择器清理（阶段 6 后续）

## 1. 目标与边界

按 [去版本化与架构重构规划](../architecture/studio-deversioning-and-modularity-plan.md) 阶段 6 收尾列出的两项可选项执行：① 其余 1 Hz 轮询/读命令的写库审计与修复；② 拆分后样式表的死选择器保守清理。命令面（38 条）、契约、权限、DOM 文案与 34 ACC 不变；不改写库 CAS 语义与错误码。`scripts/contracts/*` 历史元门控表重启仍单独排期，本轮不触碰。

## 2. 提交

| 提交 | 内容 |
| --- | --- |
| `857131f` | `session_evidence` 的只读动作（`status`/`trace`/`export-redacted`）不再写回 `workbench.session_evidence`；仅变更动作保存，保存复用命令入口读取的快照做 CAS（去掉保存前重读）。新增 `apps/workbench-desktop/src/bin/tests/session_evidence_tests.rs`（只读不建行、变更走入口快照）；`scripts/measure-workbench-status.mjs` 增加 `session_evidence` 采样 |
| `94c3f77` | `StorySkill::open` 在无已存快照时不再立刻落库默认快照，改为首次变更动作再写；新增单测 `opening_without_saved_state_does_not_write_until_first_action` |
| `1ea0981` | 清理 `ui/night/styles/{base,layout,responsive-legacy,night,panels}.css` 中无法匹配当前 TSX/HTML 的选择器（旧浅色壳与已退役直播组件）与随之孤立的 `@keyframes beat`；存活选择器顺序与级联不变 |

## 3. 读路径写库审计

审计口径：桌面命令目录 38 条中，凡读分支在正常路径上触碰 SQLite 写接口（`save_workbench_setting`/`compare_workbench_setting`/`persist_setting_state`/领域 `persist`）即记为写库；写分支以入口快照做 CAS 的既有约定保持不变。

| 命令 / 路径 | 审计前 | 处置 |
| --- | --- | --- |
| `unattended_safety { action: status }` | 阶段 6 `e30d886` 已修复 | 保持；`Status` 不写库 |
| `playback_checkpoint_command { action: status }` | 阶段 6 `e30d886` 已修复 | 保持；`Status` 不写库 |
| `session_evidence`（`status` / `trace` / `export-redacted`） | 命令尾部无条件 `save_session_evidence`，只读动作每次轮询写一行 `settings`（`updated_at` 刷新） | **`857131f` 修复**：只读动作不保存；变更动作以入口 `expected` 快照做 CAS |
| 故事技能打开（`story_skill` 读取触发 `StorySkill::open`） | 无已存快照时 `open` 立即 `persist()` 默认快照，首次打开页面即写库 | **`94c3f77` 修复**：打开保持纯读，首次变更动作才落库 |
| 叙事库 / 七域记忆 / 会话证据领域打开 | 打开只解析已有 JSON 或返回空快照，无写库 | 无需改动 |
| `live_inbox status` 及收件箱读分支 | 写调用仅出现在偏好/策略/桥地址等显式变更分支 | 无需改动 |
| 视觉设置、语音库、视频库、聊天配置、FAQ 目录读分支 | 写调用仅在显式保存分支（`persist_setting_state`/`compare_workbench_setting`） | 无需改动 |
| `live_config` / 启动装配读分支 | 只读磁盘配置与检查结果 | 无需改动 |

## 4. 测量（`session_evidence`，真机 WebView2，隔离数据根）

同一脚本同一参数（`node scripts/measure-workbench-status.mjs --polls 12`）在 `857131f` 前后各跑一次，读 `settings.updated_at` 判定写库。输出留存 `target-windows/tmp/workbench-status-write-{before,after}/measure.json`。

| 命令（只读动作） | 修复前写次数 | 修复后写次数 | 修复前延迟 p50 / p95 / mean | 修复后延迟 p50 / p95 / mean |
| --- | --- | --- | --- | --- |
| `unattended_safety`（对照） | 0 / 12 | 0 / 12 | 7.5 / 11.6 / 7.86 ms | 6.7 / 9.1 / 6.39 ms |
| `playback_checkpoint_command`（对照） | 0 / 12 | 0 / 12 | 10.6 / 11.7 / 10.18 ms | 7.5 / 11.1 / 7.65 ms |
| `session_evidence` | **12 / 12 次轮询** | **0 / 12** | 31.5 / 35.0 / 30.09 ms | **10.6 / 17.3 / 10.12 ms** |

- 本轮新增的 `session_evidence` 只读轮询写库：**12 → 0**（1 Hz 轮询下每秒写事务 1 → 0）；延迟中位数约降 66%（31.5 → 10.6 ms）。对照组两次读数都在 6–12 ms 区间，属调试构建抖动，写次数为主判据。

## 5. CSS 死选择器清理

- 判定面：`ui/night/**/*.tsx` 的 `className`（含字符串字面量、三元/拼接表达式中的字面量片段）、`tone` 属性、技能卡动态 `skill-<key>` 前缀与 `id=` 字面量；另核对无 `classList`/`setAttribute('class')` 等运行时拼类。选择器含任一不可达类名或 ID 即视为死选择器；仅当规则内全部选择器失效时删除整条规则，`@media` 内全部失效时删除该块；`@keyframes beat` 仅被已死的 `.meter i` 引用，随之移除。
- 结果：5 个样式文件共删 205 行（新增 4 行注释修订），源 CSS 44.3 kB → 32.2 kB（−27.3%）。

| 文件 | 清理前字节 | 清理后字节 |
| --- | --- | --- |
| `base.css` | 1,714 | 1,620 |
| `layout.css` | 8,416 | 4,477 |
| `responsive-legacy.css` | 8,443 | 3,448 |
| `night.css` | 16,286 | 13,998 |
| `panels.css` | 9,420 | 8,651 |

- 构建产物：`workbench-BXSDhKt7.css` 41.20 kB → **29.02 kB**（gzip 10.47 kB → **7.56 kB**，−29.6% / −27.8%）；JS `workbench-Dujl9At0.js` 466.55 kB / gzip 144.60 kB（体积基本不变，文件名哈希随其引用的 CSS 资源名变化）。
- 保留核对：动态类 `lamp`/`hot`/`chosen`/`subactive`/`banner`/`alert`/`mutedNow`/`error`/`on`/`active` 均有规则保留；原样式中本就不存在 `.skill-*` 规则，动态 `skill-<key>` 未丢样式。

## 6. 验证读数

| 项 | 读数 |
| --- | --- |
| `cargo test -p nai-studio` | **107 passed / 0 failed**（首跑 `danmaku_bridge::subscription_reconnect_revokes_stale_candidates` 瞬时失败，单跑与全量复跑均通过） |
| 桌面 `cargo test --bin nai-workbench` | **69 passed / 0 failed / 6 ignored**（新增证据回归 2 项） |
| `cargo xtask check --profile workbench`（本机） | 依赖边界 19 包、`nai-xtask workbench_tests`、`nai-studio` 107/0 通过；停在已知无 symlink 特权的 `nai-foundation-sqlite::v561::tests::rejects_symlink_escape_when_parent_exists`（`os error 1314`），断言未放宽，以 CI 同参结果为准。中途两次 `link.exe` `LNK1104` 为存量瞬时链接失败，重试即过 |
| 桌面 `cargo clippy --offline --all-targets -- -D warnings` | 通过（0 告警） |
| `node scripts/build-workbench-ui.mjs`（含 `tsc --noEmit`） | 通过；CSS 29.02 kB / gzip 7.56 kB、JS 466.55 kB / gzip 144.60 kB |
| `node scripts/check-workbench-architecture.mjs` | 通过：38 条命令（注册 38 / manifest 38 / 授权 38 / 前端字面量 37） |
| `node scripts/workbench-commands.mjs --check` | 38 条命令、4 组权限无漂移 |
| `node --test tests/contracts/{workbench-source,foundation,preparation,publication,workbench-ci}.test.mjs` | **21 passed / 0 failed** |
| `node --test tests/v561/*.test.cjs`（`NAI_CONTRACT_PYTHON` 指向 `.nai-python`） | **71 passed / 0 failed** |
| 双宿主走查 `check-workbench-pages.mjs --host both` | **32/32 clean**，runtime exceptions 0 |
| 双宿主视口 `check-workbench-viewports.mjs --host both` | **36/36 通过**，溢出/越界/遮挡/异常 0 |
| 双平台 CI（run `52412491522`，head `1ea0981`） | Windows / Ubuntu 均 `completed/success`，各 24 步全 success（Ubuntu `23:56:00Z→00:07:10Z`、Windows `23:55:59Z→00:20:42Z`） |
| 测量脚本（§4） | `session_evidence` 12 → 0 写；对照组 0 写 |

## 7. 遗留与后续

- 阶段 0–6 与其两项可选后续（读路径写库审计、CSS 死选择器清理）全部落地。
- `scripts/contracts/*` 历史元门控表（`npm-scripts.mjs` 等）在当前仓库已漂移、未纳入门控，重启需单独排期。
- CSS 清理仅按静态可达性判定，未做视觉像素比对；双宿主 16 页 × 2 宿主截图与 36 组视口读数作为回归依据，产物留存 `target-windows/tmp/v561-pages-css/` 与 `v561-viewports-css/`。
