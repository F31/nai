# V6.1 清理第一批：旧 clip 预览栈、2D character 链与无消费者依赖

日期：2026-12-31　·　范围：引擎 `avatar`/`live`、`nai-media-core`、`nai-contracts`、四个 `Cargo.toml` 与两处锁文件、`platforms.json`、架构守卫退役清单
决策：[ADR 0217](../adr/0217-retire-clip-preview-and-character-chain.md)　·　前序：[TTS 投递策略](2026-12-31-v61-tts-delivery-mode.md)（提交 `c9493e8`、`17ec736`）

## 1. 删了什么

| 面 | 删除内容 | 行数 | 判据（为什么死） |
|---|---|---|---|
| 引擎旧裁剪预览栈 | `avatar/preview.rs`、`avatar/batch.rs`、`avatar/frame_feed.rs`、`avatar/input.rs` | 1,511 | `preview` 只被自身引用；`batch`/`frame_feed` 只被 `preview` 引用；`input.rs` 文件头自述当前 worker 不消费；直播走 `avatar/stream.rs` + `speech/stream_synthesis.rs` |
| 引擎旧常驻所有者 | `avatar/worker.rs` 的 `Resident`、`validate_header`、`validate_ready` 及 3 个用例（含 1 个 `#[ignore]`） | 456 | 只剩 `Resident` 自己在用；`avatar/stream.rs` 有等价且被直播路径使用的 `header`/`ready` |
| 引擎旧控制入口 | `live/task_control.rs` | 418 | 对应 bin 已在 ADR 0213 退役，模块无第二读者 |
| media-core 角色链与视频时钟 | `character_host.rs`、`character_license.rs`、`character_workbench.rs`、`video_clock.rs` | 1,301 | 仅内部互相引用，全仓无消费者 |
| contracts 角色约束 | `character.rs` 与 `lib.rs` 的 13 个 re-export | 336 | 只被已删除的角色链使用；proto/生成绑定的 `Character*` 消息保留 |
| 未使用依赖 | 桌面 7 条（`httparse`/`socket2`/`nai-avatar-2d`/`nai-plugin-sdk`/`nai-avatar-files`/`nai-media-core`/`nai-kernel`）、`nai-studio` `zeroize`、`nai-llm-openai` `sha2`、`public-output-keeper` `tempfile` | — | 各自包源码与测试零引用；两处 `Cargo.lock` 随之重生成 |

守卫同步：`schemas/platform-matrix/platforms.json` 的 `shared-frame-slots` 不再登记 `avatar/preview.rs`；10 条退役路径写入 `scripts/check-workbench-architecture.mjs::RETIRED_PATHS`。`avatar/worker.rs` 现在只负责 `BackendSpec`/`Config`/`validate` 与信封用例（722→255 行）。

## 2. 读数

| 项 | 读数 |
|---|---|
| 提交 | `a57a5e6`（清理，23 文件 **+17/−4,107**）；`17ec736`（5 文件测试 lint 与 warmup 注释） |
| 架构守卫 / 自测 | 通过（38 命令 / 490 历史路径）；**17/17** |
| 契约 node 套件 / 平台矩阵 | **283/283** / **23/23**（合计 306/306） |
| 引擎库 `--lib` | **133 passed / 2 failed / 7 ignored**（2 项 `native_*` 需 `NAI_AVATAR_PYTHON`；较上轮 154/2/10，减少的 21+3 个用例全在被删模块内） |
| `nai-media-core` / `nai-contracts --lib` | **106/0**（+7）/ **18/0**；`avatar_stream_contract` 1 项因缺 `NAI_AVATAR_PYTHON` 失败（既有环境边界） |
| `nai-llm-openai` | lib **32/0**，集成 5/2/10 全绿 |
| 桌面 `--bins` | **78 passed / 0 failed / 6 ignored** |
| composer / 宿主 `--lib` | **23/0** / **23/0** |
| xtask `--lib`、`check-deps` | **64/0**；`dependency boundaries passed: 20 workspace packages` |
| 34 ACC `check-acceptance-registry` | **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| 凭据扫描 | **4,009 文件 0 诊断**（文件数随删除下降） |
| clippy | `--workspace --all-targets -D warnings` **0**（提级：此前仅默认目标）、桌面 `-D warnings` **0** |
| rustfmt | 改动文件 `rustfmt --edition 2024 --check` 通过 |

**未运行**（不宣称）：`cargo xtask test --suite contracts` 与 `cargo xtask schema --check`（本机无 protoc 3.21.12，环境边界）；验收 Python 套件与 `p3-*` 真机；数字人端到端；CI 结果未观测。

## 3. 副作用与遗留

- `plugins/avatar-2d` 与 `crates/nai-plugin-sdk` 现在没有任何外部依赖方（只有自身用例），**本轮未删**：是否保留插件 SDK 作为扩展点需要单独裁定，列为下一批候选；若删，workspace 成员 20→18，`check-deps` 计数与平台矩阵需同步。
- 桌面壳失去 `nai-media-core`/`nai-kernel` 直连后，S2「桌面收回底层 crate 直连」已部分达成，剩余（`nai-audio-cpal`、`nai-foundation-sqlite`、`nai-public-output-keeper` 等）仍在原计划内。
- 本机缺 protoc 导致的两项 xtask 门控与前几轮一致，不是本轮引入。
