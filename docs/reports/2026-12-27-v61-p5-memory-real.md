# 2026-12-27 V6.1 P5 实施包真机收口与归档（`persist-story-and-viewer-memory`）

依据 [`persist-story-and-viewer-memory` 归档提案](../../openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/proposal.md)、[P5 实施记录](2026-12-26-v61-p5-memory.md) 与 [夜航总规格](../development-plan.md)。本轮只完成 P5 实施包唯一未勾项 **2.3**：在真实桌面宿主上以隔离数据根验证 I03 七域记忆与 D03 四类崩溃点的真实强杀/重启，随后勾选任务、重跑门控并按 OpenSpec 流程归档；不改生产代码、不改 34 ACC。

## 1. 本轮结果

- 新增 `scripts/check-v561-p5-memory-real.mjs`：启动真实 `nai-v561-voice-workbench.exe`（隔离 `--data-root`），经 WebView2 CDP 调 `window.__TAURI__.core.invoke` 驱动 `v561_memory` 与 `v561_playback_checkpoint_command`，进程间用 `taskkill /T /F` 真实强杀并重启同一数据根；输出 `result.json`（110 项 `checks`、最终记忆/断点快照与调用记录）。
- 实跑结果：`[p5] ok 110 checks`（`target-windows/tmp/v61-p5-memory-real/result.json`），6 次启动/强杀，覆盖 I03 全部条目与 D03 四类崩溃点。
- 勾选 `persist-story-and-viewer-memory` 2.3，归档为 `openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/`，主规格 `openspec/specs/seven-domain-memory/spec.md` 建立（3 需求），OpenSpec 全量 **205 passed / 0 failed**。
- 门控重跑：桌面串行 **169/0/6**、host `--lib` **21/0**、桌面 clippy 通过、`tests/v561` **54/54**、schema **35/327 无漂移**、secrets **4072 文件 0 诊断**、registry 34 ACC **2/1/31 未改**、`git diff --check` CLEAN。

## 2. 真机证据（I03 与 D03）

### 2.1 执行条件与命令

- 宿主：`target-windows/build/debug/nai-v561-voice-workbench.exe`；数据根：`target-windows/tmp/v61-p5-memory-real/data/`（真实 SQLite `nai.db` + `workbench_setting` CAS，跨进程保持）。
- 命令：`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-p5-memory-real.mjs --out target-windows/tmp/v61-p5-memory-real`
- 证据目录（不入版本库）：`result.json`、`data/`、`run-l1-memory.stderr.log` … `run-l6-discard-and-dedup.stderr.log`、6 个独立 `webview2-l*` 配置目录。
- 每次断言同时写入 `checks[]`；`result.json` 含 `snapshots`（`afterMemory`/`afterRestart`/`finalMemory`/`finalCheckpoint`）与 `transcript`（原始命令返回）。

### 2.2 I03 七域记忆（启动 1 → 启动 2 跨进程保持）

| 验收点 | 读数（`result.json`） |
| --- | --- |
| 七域与初始状态 | `schema_version=1`、7 域齐全、条目/临时/已播/墓碑/代次全 0、`resume=null` |
| 同名异人 | 同一 `room-a` 下 `u-1` 与 `u-2`（内容同含昵称「阿甲」）分别只查到自己的条目；键 `audience\|抖音\|room-a\|u-1\|nickname` 与 `…\|u-2\|nickname` 互不可见 |
| 跨房隔离 | 同一 `u-1` 在 `room-a` 与 `room-b` 各自只见本房条目（`房间B的u1：偏好海图` 不出现在 `room-a`） |
| 无 UID | 观众域写入缺 UID 返回 `MEMORY_IDENTITY_REQUIRED`；`temporary-context` 仅进入临时上下文（计数 1），观众查询为空，条目中无 `uid=""` 观众项 |
| 可用范围与摘要 | `scope=decision` 查不到 `summary` 条目；`summary{scope:summary}` 只返回 `program`/`persona` 两条，不含 `work` 域与观众条目 |
| 已播事实 | `record-played-fact` 后 `played_fact_count=1`；纠错/遗忘/过期清理后仍为 1 |
| 续讲游标 | `Partial`、`Unknown` 均返回 `MEMORY_INCOMPLETE_PLAYBACK`；仅 `Complete` 提交 `resume{program_id:night-01,branch_id:main,version:1,sample_offset:4800,sentence_index:2}`；重启后 `Partial` 仍被拒绝且游标不变 |
| 纠错 | `correct` 后版本 1→2、内容为纠错文本、`history_len=1`、`prefetch_epoch+1`；旧代次 `check-prefetch=false`、新代次 `true`；查询只返回新版本 |
| 遗忘 | `forget` 后条目不可查、`tombstone_count=1`、代次 +1、旧代次失效；重复遗忘 `MEMORY_NOT_FOUND` |
| 过期与临时 TTL | 过期条目在 `purge-expired` 前已对查询不可见；清理后条目移除、`tombstone_count=2`、`temp_context_count=0`、代次再 +1；`resume` 与 `played_fact_count` 不变 |
| 跨进程持久化 | 强杀并重启到新宿主进程后：5 个条目（含纠错版本 2）、2 墓碑、1 已播事实、`prefetch_epoch=12`、`resume` 与强杀前逐字段一致；当前代次有效、上一代次失效；`summary` 仍 2 条 |

### 2.3 D03 四类崩溃点真实强杀/重启与去重事务

四类崩溃点均以 `taskkill /PID <pid> /T /F` 在阶段命令落盘后强杀宿主，再以新进程启动同一数据根继续验证：

| 崩溃点 | 强杀前状态 | 重启后归位 | 关键断言 |
| --- | --- | --- | --- |
| 待合成 `crash-pending-synthesis` | `Submitted`、`last_played_sample=0` | `restart` 清退，`cleared.reason=restart-before-first-sample`；旧 epoch `sample` 返回 `CHECKPOINT_STALE_EPOCH`；`restart_epoch=1` | 不清退成部分/未知，不提交 |
| 合成未播 `crash-synthesized-not-played` | `Submitted`、`synthesized=true`、0 采样 | `restart` 清退，`restart-before-first-sample`；`committed_tx_count=0`；`restart_epoch=2` | 不产生 `Partial`/`Unknown`/提交 |
| 首采样后 `crash-after-first-sample` | `Playing`、`last_played_sample=1200` | `restart` 置 `Partial`、`last_played_sample=1200`、`prefetch_cancelled=true`；`restart_epoch=3` | 旧 epoch `sample` 与迟到 `device-complete` 均被 `CHECKPOINT_STALE_EPOCH` 拒绝；不提交 |
| 末采样后提交前 `crash-last-sample-before-commit` | `Playing`、`last_played_sample=4800`（=期望） | `restart` 置 `Unknown`、取消预取、`committed_tx_count=0`；`restart_epoch=4` | 不自动升级为完播 |

显式处置与去重事务（强杀重启后）：

- `resolve-unknown {disposition: explicit-complete-after-verification, verified_samples: 4800}`：`Complete`、`committed_tx_count=1`、`dispositions` 记 `explicit-complete-after-verification`；再次 `resolve-unknown` 返回 `CHECKPOINT_STATE_CONFLICT`；重复 `device-complete` 幂等返回，`committed_tx_count` 仍 1。
- 第二次 Unknown（`crash-discard-unknown`，同样在 `last_played_sample=4800` 后强杀）经 `restart` 置 `Unknown`（`restart_epoch=5`），`resolve-unknown explicit-discard` 清退并在 `cleared` 与 `dispositions` 留痕，`committed_tx_count` 不变，前一个已确认任务保持 `Complete`。
- 正常任务 `normal-complete-dedup`：`prepare → synthesized → sample(2400) → device-complete(4800)` 提交 `Complete`，`committed_tx_count=2`；重复 `device-complete` 幂等仍为 2；同任务 epoch 2 的 `prepare` 返回 `CHECKPOINT_STALE_EPOCH`。
- 最终断点视图：`active` 保留 `crash-after-first-sample(partial)`、`crash-last-sample-before-commit(complete)`、`normal-complete-dedup(complete)`；`cleared` 含 3 条（两个 `restart-before-first-sample`、一个 `explicit-discard`）；`committed_tx_count=2`、`restart_epoch=5`；仍为 `Partial` 的任务旧 epoch 持续被拒绝、无自动续播。

### 2.4 分析脚本与边界说明

- 脚本第一次失败仅因测试自身时序假设（两个 350ms TTL 的临时上下文之间调用超过 TTL，首个已失效导致计数为 1），改为允许 `1..=2` 后重跑全过；未改产品代码，未放松产品断言。
- 证据经真实宿主 WebView2/Tauri 命令面取得（与 UI「记忆」面板调用同一 `v561_memory`/`v561_playback_checkpoint_command` 接口），未以单测/桩替代；未补 UI 截图与真实语音链路（见 §4）。
- 进程强杀为真实 `taskkill /T /F`；每次重启使用同一 `--data-root` 与全新 `LOCALAPPDATA` WebView2 配置目录，6 次启动共 5 次 `restart` 归位。

## 3. 归档结果

- 归档前勾选 `persist-story-and-viewer-memory` 2.3（附实测读数与证据路径），运行：

  ```
  ./node_modules/.bin/openspec validate persist-story-and-viewer-memory --strict --no-interactive
  ./node_modules/.bin/openspec archive persist-story-and-viewer-memory -y
  ```

  输出：`Task status: ✓ Complete`、`Specs to update: seven-domain-memory: create`、`Applying changes to openspec/specs/seven-domain-memory/spec.md: + 3 added`、`Change 'persist-story-and-viewer-memory' archived as '2026-12-27-persist-story-and-viewer-memory'.`
- 归档位置：`openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/`；旧路径 `openspec/changes/persist-story-and-viewer-memory/` 已移除。
- 新主规格：`openspec/specs/seven-domain-memory/spec.md`。归档生成的 `## Purpose` 占位文案导致 `openspec validate --all` 1 项失败；已写入真实 Purpose（七域隔离、身份/可用范围、`Complete` 续讲、纠错遗忘预取失效、已播事实只追加、五态检查点、四类崩溃点、显式处置与去重事务），重新校验 **205 passed / 0 failed**；`openspec list --archived` 列出该归档名。

## 4. 验证门控读数（2026-12-27，归档前工作树）

| 检查 | 结果 |
| --- | --- |
| 真机 P5 验收 `check-v561-p5-memory-real.mjs` | **`[p5] ok 110 checks`**（6 次启动/强杀，约 20s） |
| 桌面串行 Rust 单测（`--bin nai-v561-voice-workbench -- --test-threads=1`） | **169 passed / 0 failed / 6 ignored**（21.72s） |
| `cargo clippy --offline --manifest-path apps/workbench-desktop/Cargo.toml --all-targets -- -D warnings` | 通过（19.47s） |
| host `cargo test --offline -p nai-workbench-host --lib` | **21 passed / 0 failed**（0.67s） |
| `tests/v561/*.test.cjs` | **54 passed / 0 failed**（4.64s） |
| `cargo xtask schema --check` | 35 capabilities（3 frozen, 32 draft）/ 327 messages，无漂移 |
| `cargo xtask check --secrets` | 4072 文件通过，0 诊断产物 |
| `openspec validate --all --strict --no-interactive` | **205 passed / 0 failed**（归档并修 Purpose 后） |
| `node scripts/check-v561-registry.mjs` | 34 ACC，2 passed / 1 blocked / 31 pending（未改） |
| 双宿主走查 / 视口 | 沿用本轮前序同 HEAD 读数 **32/32 clean**、**36/36（90/90 断言）**；本轮未改前端或 Rust 源码、未重编 exe |
| 本机 `cargo xtask check --profile workbench` | 仍停在 `nai-foundation-sqlite` symlink 特权用例 `os error 1314`（未放宽断言，以 CI 同参为准） |
| `git diff --check` | CLEAN |

## 5. 边界与未闭环

- 本轮未改生产代码与前端：仅新增验收脚本、OpenSpec 归档/主规格、报告与文档同步；34 项 ACC 与 `tests/v561/registry.yaml` 未改。
- 真机证据为**命令面与进程级**：经真实宿主 Tauri 命令验证七域记忆/断点状态机与 SQLite 持久化、真实强杀重启；未以 UI 截屏、真实平台房间或真实语音播放链路复验（记忆游标当前由操作员命令提交，宿主未自动把语音设备回执接到 `v561_memory` 续讲游标，属既有实现边界）。
- 总规格 `implement-v61-night-studio` 的 6.1、6.2 已有本轮证据，但总规格任务仍按整包验收口径保持未勾（该文件 0 项已勾），证据登记在 [发布核对口径](2026-12-27-v61-release-qualification-runbook.md) §4。
- 其余 6 个实施包（`introduce-live-director`、`orchestrate-live-interaction`、`add-storytelling-skill`、`add-unattended-safety`、`bind-director-to-avatar`、`qualify-autonomous-live`）继续活动未归档；真机 A–H 与 34 ACC 仍待操作员。
- 归档主规格只含 `seven-domain-memory` 一个能力目录（`playback-checkpoint-recovery` 的 M03 需求与 M01/M02 同处该规格内，随 `seven-domain-memory` 一并落入主规格）；未新建第二个主规格目录。

## 6. 提交与 CI

- 提交 `553018a`（`chore(openspec): archive persist-story-and-viewer-memory after real-host evidence`，12 文件 +828 −15，含 4 项 rename）已推送 `62859ab..553018a`。
- CI run `52132305387`（head `553018a8a93bccd0e9078b2b993b23c39a557732`，40 位与本地一致）双平台 `completed/success`：Ubuntu `15:45:01Z→15:52:35Z`、Windows `15:45:03Z→16:13:05Z`，各 22 步 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `15:45:58Z→15:51:39Z` / Windows `15:46:57Z→16:03:34Z`）。稀疏观测窗口 `15:45:11Z→16:21:47Z`（4 分钟间隔），完成态三次读到（`16:13:34Z`、`16:17:39Z`、`16:21:43Z`，age 1716/1961/2205），窗口内无配额提示。
- 本机 `cargo xtask check --profile workbench` 的 symlink 限制不变（`os error 1314`），CI 同参 step 12 双平台通过为真实读数。
