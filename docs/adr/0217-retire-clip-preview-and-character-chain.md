# ADR 0217：退役旧 clip 预览栈、2D character 链与无消费者依赖

日期：2026-12-31　·　状态：Accepted（即日实施）
依据：[V6.1 完整设计方案](../nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md) §11.1、[ADR 0213](0213-rust-first-cleanup-and-port-inversion.md)、[Rust 优先模块化重构规划](../architecture/rust-first-modular-refactor-plan.md)、[清理报告](../reports/2026-12-31-v61-cleanup-batch-one.md)

## 场景与上下文

数字人直播的语音与画面走 `speech/stream_synthesis.rs` + `avatar/stream.rs::Resident`（进程内映射帧池、逐句合成、GPU 逐段生成）。仓库里还并行留着上一代「整段音频先合成 → 封存 PCM → 分段 clip 预览」的实现，以及一套 2D 角色/资产授权链。逐文件核实后，两套东西的生产调用方都是零：

- `avatar/preview.rs` 只被自己使用；`avatar/batch.rs`、`avatar/frame_feed.rs` 只被 `preview.rs` 使用；`avatar/input.rs` 文件头自述「当前 worker 不消费这些」。
- `avatar/worker.rs::Resident` 与它的两个校验函数只剩一个 `#[ignore]` 维护用例在用——直播路径的常驻进程与 ready 校验收口在 `avatar/stream.rs` 的同名函数里。
- `live/task_control.rs` 的子进程入口已在 ADR 0213 退役，模块本身没有第二个读者。
- `nai-media-core` 的 `character_{host,license,workbench}.rs`、`video_clock.rs` 与 `nai-contracts` 的 `character.rs` 只在这条链内部互相引用。
- 桌面壳声明了 7 个源码零引用的依赖，`nai-studio`/`nai-llm-openai`/`public-output-keeper` 各有一条。

## 决策

1. **删除引擎旧 clip 预览栈**：`avatar/{preview,batch,frame_feed,input}.rs`；`avatar/mod.rs` 去掉四条模块声明。
2. **`avatar/worker.rs` 收敛为后端描述与配置**：删除 `Resident`、`validate_header`、`validate_ready` 及依赖它们的 3 个用例（含 1 个 `#[ignore]` 维护用例）；保留 `BackendSpec`、`Config`、`SafetensorsBackend`、`Config::validate` 与 4 条信封/配置用例。
3. **删除 `live/task_control.rs`**（对应 bin 已在 ADR 0213 退役），`live/mod.rs` 去掉声明。
4. **删除无消费者的领域模块**：`nai-media-core` 的 `character_host.rs`/`character_license.rs`/`character_workbench.rs`/`video_clock.rs`；`nai-contracts` 的 `character.rs` 及 `lib.rs` 中 13 个 re-export。**proto 与生成绑定里的 `Character*` 消息保留不动**。
5. **删除 10 条未使用依赖并重生成两处锁文件**：桌面 `httparse`/`socket2`/`nai-avatar-2d`/`nai-plugin-sdk`/`nai-avatar-files`/`nai-media-core`/`nai-kernel`；`nai-studio` `zeroize`；`nai-llm-openai` `sha2`；`public-output-keeper` `tempfile`。
6. **守卫同步**：`schemas/platform-matrix/platforms.json` 的 `shared-frame-slots` 能力不再登记 `avatar/preview.rs`；10 条退役路径加入 `scripts/check-workbench-architecture.mjs` 的 `RETIRED_PATHS`，不得回归。

## 后果

- 删 4,107 行、增 17 行（23 文件，净 −4,090）；引擎库单测 154→133 passed、10→7 ignored，删除的 21+3 个用例全部属于被删模块，其余包读数不变。
- 引擎只保留一条数字人渲染与生成路径（`avatar::stream` + `speech::stream_synthesis`），不再有两套所有者并存。
- **`plugins/avatar-2d` 与 `crates/nai-plugin-sdk` 对外引用归零**：它们只剩自身用例，本轮未删——插件 SDK 是否作为扩展点保留需要单独决定，列为下一批清理候选。
- 未改 proto、命令面、权限表、前端、操作员配置与 34 ACC；历史面只读不变。
- 本机缺 protoc 3.21.12，`cargo xtask test --suite contracts` 与 `schema --check` 无法运行，契约面改由 node 套件（283+23=306）复核。

## 备选

- 保留旧预览栈「以后可能用于离线预览」：无调用方的第二套渲染所有者只会继续腐化，且与「单一职责」相悖；如将来确需离线预览，改用 `stream_output::PreparedSession` 的句子级接口。
- 一次性连 `plugins/avatar-2d` 与 `nai-plugin-sdk` 删除：超出本轮逐条核实范围，且会影响 workspace 成员与依赖边界计数，另批处理。
