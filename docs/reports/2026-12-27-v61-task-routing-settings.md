# 2026-12-27 V6.1 非真机界面剩余项：任务分配总览与系统设置快捷键/数据位置区块

## 1. 范围与结论

走查 §2 剩余的非真机界面缺口本轮一并处理（不改 Rust 源码、命令名、权限、protobuf、OpenSpec 与 34 ACC）：

- **设置 / 系统设置**：补两个独立区块——「快捷键」只列出外壳实际绑定的 `Alt+M` 紧急静音及其边界，并说明界面不提供自定义/改键；「数据位置」列出单一数据根的组成（`config.json`、`nai.db`、`assets/`、`logs/`、`recordings/`、`cache/`）、`--data-root <目录>` 启动参数与切换边界，不读取/显示绝对路径、不提供迁移或清理假控件。
- **设置 / 模型配置 → 任务分配**：占位卡替换为只读「任务分配总览」，经既有只读命令汇总当前默认文本模型、默认语音配置、本场肖像与 FlashHead 目录，给出三项预览状态与「前往 LLM 文本模型 / TTS 语音模型 / 视频模型」页签内跳转，并明确披露「按用途路由尚未接入：没有按用途选择模型的开关或字段，当前所有任务固定使用各模型的默认配置」。
- 新增纯数据模块 `apps/workbench-desktop/ui/night/task-routing-model.ts` 与 `apps/workbench-desktop/ui/night/settings-model.ts`；`pages-ops.tsx` 渲染两个区块并复用既有 `v561_tts_settings` / `v561_semantic_settings` 的只读 `read`；`ui.tsx` 的 `Card` 支持可选 `ariaLabel`。
- 新增 `tests/v561/task-routing-settings-ui.test.cjs`（4 项）；`scripts/check-v561-pages.mjs` 取消「任务分配」占位标记，新增系统设置区块断言、任务分配双宿主文本断言与加载等待。

## 2. 设计与实现

- `task-routing-model.ts`（纯函数，无 React/native/命令依赖）：
  - 输入 `tts`、`llm`、`visual`、`visualPrepared`；输出 3 行 `rows`（`llm` 回复与策略判定、`tts` 语音合成、`video` 数字人画面）、`unavailable` 与 `summary`（`已汇总 3 项默认配置 · 按用途路由尚未接入`）。
  - 文本模型行：取 `active` 与对应 `models[active].model`，未读取/未保存/无 API 返回时分别显示「尚未读取」「未保存（使用本机配置默认）」或仅名称；语音行区分 `Qwen3-TTS` 与 `audiocpp`、模型名与音色（空音色时 audiocpp 显示「音色由服务端默认」、qwen 显示「音色未填」）；画面行显示肖像名称（由选中 id 映射）、FlashHead 目录、`资源不足已阻断` 与画面准备状态；每行附固定边界说明。
  - `TASK_ROUTING_UNAVAILABLE` 明确无按用途路由字段/开关，避免把只读汇总伪装成可配置路由。
- `settings-model.ts`（纯数据）：
  - `SHORTCUT_ROWS` 仅 1 项：`Alt+M`「立即静音（紧急静音）」，说明任意页面与弹窗打开时生效、静音后须结束本场并重新开播才恢复输出、未收到回执时显示「未收到静音回执，状态未知。」；`SHORTCUT_NOTE` 说明当前仅此一项键盘快捷键且不提供自定义/改键。
  - `DATA_ROOT_ENTRIES` 列出单一数据根六类内容；`DATA_ROOT_ARGUMENT = '--data-root <目录>'`；`DATA_ROOT_NOTES` 说明默认数据目录、切换不自动迁移、不兼容数据库拒绝打开、本页不读取/显示绝对路径且不提供迁移/清理/删除操作。
- `pages-ops.tsx`：
  - `TaskRouting`（桌面宿主）：按顺序读取 `v561_tts_settings {action:'read'}` 与 `v561_semantic_settings {action:'read'}`，逐个 `await` 并在 `BUSY` 时重试一次（两个只读命令都会短暂持有宿主导入锁，首轮并发读出现 `BUSY` 导致 LLM 显示「尚未读取」，改为顺序读+重试后稳定）；读取失败显示 `message()` 文案且保留已成功的另一项；未新增命令。提供「刷新模型配置」按钮；三行各有页签内跳转按钮（经 `selectTab` 走既有未保存离开守卫）。浏览器预览只显示离线说明与未接入说明。
  - `SettingsPage`：左列「输出与画面」后追加「快捷键」卡，右列「运行与诊断」后追加「数据位置」卡；均只读，无输入或保存路径。
  - `ui.tsx`：`Card` 增加可选 `ariaLabel`，渲染为 `<section aria-label=...>`。
- 语义与限界：数据根绝对路径与迁移/清理能力后端未向界面暴露，本页不伪造路径或按钮；按用途路由无后端契约，只汇总现有默认配置并明示未接入；快捷键区块与 `session.tsx` 唯一全局 `keydown` 绑定保持一致（测试断言仅 1 处 `addEventListener('keydown')`）。

## 3. 验证读数

| 项 | 结果 |
| --- | --- |
| `node --test tests/v561/*.test.cjs`（带 `NAI_CONTRACT_PYTHON`；新增 `task-routing-settings-ui.test.cjs` 4 项） | **54 passed / 0 failed**（上轮 50） |
| `node scripts/build-v561-voice.mjs` | 74 模块，css `v561-voice-CT3tAG2A.css` 41.20 kB / js `v561-voice-CSzpSlzA.js` 450.02 kB（4.75s） |
| `node scripts/workbench-frontend.mjs` | 通过（6.02s，含既有 chunk 体积提示） |
| 重编 exe `cargo build --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` | 24.02s |
| `cargo clippy --offline --manifest-path apps/workbench-desktop/Cargo.toml --all-targets -- -D warnings` | 通过（13.28s） |
| 双宿主走查 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-settings2` | **pages 32/32 clean**（browser + webview2 `completed`，运行期异常 0）；「模型配置」`任务分配` 页签为 1 张只读总览卡；WebView2 读数：`已汇总 3 项默认配置 · 按用途路由尚未接入`、`默认文本模型：未保存（使用本机配置默认）`、`默认语音配置：audiocpp 默认 · audiocpp · cosyvoice3 · 音色由服务端默认`、`本场肖像：未选择`（`FlashHead 目录：…`）；浏览器离线说明含「任务分配仅在桌面宿主可读取本机模型配置」；「系统设置」4 卡含「快捷键」「数据位置」、`Alt+M`、`--data-root`、`nai.db`；`guard`/`ledger`/`skills`/`policy trial`/`persona trial` 回归通过 |
| 双宿主视口 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out target-windows/tmp/v61-night-ui-both16` | **36/36 场景、90/90 断言**，溢出/越界/遮挡/异常 0 |
| `cargo xtask schema --check` | 35 capabilities / 327 protobuf messages，无漂移 |
| `cargo xtask check --secrets` | 4068 文件、0 诊断工件携带凭据 |
| OpenSpec `validate --all --strict --no-interactive` | 205 passed / 0 failed |
| `node scripts/check-v561-registry.mjs` | 34 ACC，blocked 1 / passed 2 / pending 31（未改） |
| `git diff --check` | CLEAN |

未改 Rust 源码，桌面串行 Rust 单测沿用上轮 **167 passed / 0 failed / 6 ignored**。

## 4. 遗留与下一步

- 任务分配只读总览未接入按用途路由（后端无按用途选择模型的字段/命令）；若后续新增路由契约，需要同步 `task-routing-model.ts` 及其单测。
- 系统设置不显示数据根绝对路径、不提供迁移/清理（后端未暴露相应只读命令）；需要时另立契约，不在界面侧伪造。
- 操作员真机证据项（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）、TTS/数字人全链路实机界面截图、实施包归档仍未关闭；34 ACC 仍为 2/1/31。
- 非真机界面剩余项本轮清零；后续主线转为操作员真机证据与发布放行。

## 5. 提交与 CI

- 功能提交 `d142985`（`feat(v61): show task routing overview and settings shortcuts/data location`，10 文件 +510 −13）已推送 `a00d719..d142985`。
- CI run `52102940469`（head `d14298560786122208bfc7452dc3481ad5381852`）双平台 `completed/success`：`created_at=2026-12-27T11:39:38Z`、`updated_at=2026-12-27T12:01:22Z`；Ubuntu `11:39:41Z→11:50:42Z`、Windows `11:39:42Z→12:01:21Z`，两 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `11:41:04Z→11:49:16Z`、Windows `11:41:09Z→11:54:03Z`）。
- 观测窗口 `11:39:54Z→12:04:14Z`：4 分钟稀疏轮询共 7 次，其中 `11:52:03Z`、`12:00:07Z` 两次匿名 API 配额提示不据此判态，`12:04:10Z` 读到完成态后直接查询 run 与 jobs 确认。
