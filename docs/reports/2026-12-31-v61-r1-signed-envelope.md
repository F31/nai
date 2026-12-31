# V6.1 R1 第二刀：数字人控制信道签名信封统一

日期：2026-12-31　·　范围：`apps/workbench-engine/src/avatar/{envelope.rs（新增）, worker.rs, stream.rs, mod.rs}`
前序：[R1 第一刀：帧池进程内读取](2026-12-31-v61-r1-inprocess-frame-mapping.md)　·　决策背景：[ADR 0214](../adr/0214-in-process-frame-mapping-and-unsafe-adapter.md)

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 帧编码/读取 | `worker.rs` 与 `stream.rs` 各有一份 `read_event`，各自拼 `u32::le_bytes` 前缀并校验 `1..=16384` | `avatar::envelope::read::<M>()` 一份实现，空帧/超限帧在分配前拒绝，截断映射为 `IoFailed` |
| HMAC | 两处各自 `encode_to_vec` → `hmac::sign` → 再 `encode_to_vec`；验签各自 `take(mac)` → `hmac::verify` | `envelope::Key::{seal, open, sealed}`：`mac` 清空后签名、验签时剥离 `mac` 再校验；超限编码映射为 `ResourceExhausted`，验签失败统一 `AuthenticationFailed` |
| 写入线程 | 两处各写一份 `write_all(len)` + `write_all(bytes)` + `flush` 的泵线程 | `envelope::pump(output, rx)` 一处实现 |
| 类型适配 | 两套协议各自直接操作 `mac` 字段 | `envelope::Signed` 只暴露 `take_mac` / `put_mac`，实现于 `studio_avatar::{Request, Event}` 与 `studio_avatar_stream::{Request, Event}` |
| 线上格式 | — | **不变**：`<I` 小端长度前缀 + 确定性 protobuf；`mac` 仍是消息第 16 号字段；Python worker 零改动 |

`envelope.rs` 只依赖 `nai-contracts`、`prost`、`ring` 与 `std`，不引入新 crate、不触碰 `unsafe`、不改配置 schema 与命令面。

## 2. 关键实现事实

- **签名字节序与 Python 参考实现逐字节一致**：Rust `sealed()` 先 `put_mac(vec![])` 再对 `encode_to_vec()` 求 HMAC-SHA256，与 Python `hmac.digest(token, SerializeToString(deterministic=True), 'sha256')` 同义；写回 `mac` 后再编码发送，接收端剥离 `mac` 重算。`envelope.rs` 内嵌了一条由 Python `studio.avatar_worker_pb2` 现算出的黄金向量（key `bytes([7])*32`、`version=WIRE_VERSION_CURRENT`、128 字节含 `mac`），Rust 断言完整帧字节逐字节相等。
- **反证**：首轮测试因夹具漏写 `version` 字段出现 red（Rust 编码含 `08 06`，夹具 126 字节缺该字段），重新以 Python 生成含 `version=6` 的 128 字节向量后 green；说明黄金向量确实约束到消息体而非仅长度。
- **空帧口径收敛**：原 `worker.rs` 与 `stream.rs` 都拒绝 0 长帧，现统一在 `envelope::read` 的 `size == 0 || size > MAX_FRAME` 分支返回 `ProtocolError`，两条路径不再分叉。
- **验证语义保持**：`open()` 先剥 `mac` 再校验，成功与失败都保持调用方原有的「先验签、再校验头/序号」顺序；`worker.rs::next` 与 `stream.rs::authenticate` 的调用点未变。

## 3. 证据

| 项 | 读数 |
|---|---|
| 引擎 `avatar::envelope` | **4 passed**（Python 黄金向量逐字节、两协议往返 + 篡改/换钥拒绝、空/超限/截断帧、泵送帧格式） |
| 引擎 `avatar::` | **42 passed / 2 failed / 3 ignored**（2 项 `native_*` 需本机设 `NAI_AVATAR_PYTHON`，为既有环境边界，非本轮回归；较上一刀 38 +4） |
| 桌面 `--bins` | **77 passed / 0 failed / 6 ignored**（基线不变） |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **14/14** |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| 契约 + 平台矩阵 | **306/306** |
| 验收脚本 | **96 pass / 0 fail / 3 skip**（跨语言解释器未设） |
| OpenSpec | **207 passed / 0 failed** |
| clippy | 引擎 `--all-targets -D warnings` 0；workspace 默认目标 `-D warnings` 0 |
| 桌面 clippy / xtask / 锁文件 | 未改桌面与依赖，未重跑（本轮只动引擎内部模块） |

**未验证**（不宣称）：数字人端到端场次、`p3-trial`/`p3-perm`/`p3-llm`/`p3-bridge` 真机脚本；本机 `cargo clippy --workspace --all-targets` 在 `adapters/llm-openai` 测试目标报既有 `manual_contains` / `single_element_loop`（与本轮无关，未改）。

## 4. 本轮未做（R1 其余与后续阶段）

- R1 余项：`BackendSpec::{NativeRust, IsolatedWorker}` 取代 `worker::Config::python: PathBuf` 与桌面 `python_executable` / `.py` 字面量（需同步 `avatar-worker.schema.json`、`live-session.schema.json` 的 `worker` 字段、`live/control.rs` 校验与 `PreparedSession::prepare_in` 签名链）；停用 `packages/contracts-python` 的 `_pb2.py`。
- S1：`nai-composer` 抽取（`inbox_runtime.rs`、`workbench.rs` 业务分支与 38 命令转发）。
- 守卫补强：可把「除 `adapters/shared-memory` 外全仓零 `unsafe`」和「R1 去 Python 字面量（例外清单只减不增）」写成静态判据。
- 音频控制面（`audio/pcm.rs`、`audio/stream_audio.rs`、`live/continuous_session.rs`）仍有各自 HMAC 编解码，是否迁入同一 `envelope` 组件待后续评估（本轮按计划只覆盖数字人两条控制信道）。
