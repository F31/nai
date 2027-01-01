# 报告：S2 第一块摘除——语音录制门面进 host（2027-01-01）

对应 [ADR 0228](../adr/0228-voice-recorder-host-facade.md)。执行 ADR 0227 例外清单的第一块摘除。

## 摘除顺序的重新评估（只读分析）

| 候选块 | 字面引用 | 实际深度 | 结论 |
|---|---|---|---|
| `nai_foundation_sqlite` | 6 处 | **最深**：`DataRoot` 作为持久化句柄穿透 6 个模块；装配点直接构造 `SqliteLibraryStore`/`SqliteSevenDomainMemoryStore`/`SqliteStoryStore` 注入 studio 端口；另用 `persist_setting_state`/`setting_state`/`data_path` 与 `AssetKind`/`ImportOptions`/`StoreError`/`WorkbenchSetting` | 需整套端口设计（设置持久化、资产导入、设置枚举、路径解析），多轮推进 |
| `nai_audio_cpal` | 3 处 | **最浅**：仅「枚举默认输入设备 → 开始录制 → 停止取 WAV/时长/溢出」 | 本轮摘除 |
| `nai_llm_openai` | 35 处 | 中等偏深：FAQ 语义运行 + 凭据保险库、TTS 设置发现/音色、setup 配置解析 | 待后续 |

## 实施

- `crates/nai-workbench-host/src/voice_recorder.rs`（新增 42 行）：`start_default() -> Recorder`、`Recorder::{overflowed, stop}`、`stop() -> Clip { wav_bytes, duration_ms }`（host 自有数据形状）；错误沿用命令面既有 `VOICE_RECORD_UNAVAILABLE` / `VOICE_RECORD_TOO_SHORT`；`Recorder` 丢弃即停流语义与适配器一致。`lib.rs` 注册模块，`Cargo.toml` 增 `nai-audio-cpal={path="../../adapters/audio-cpal"}`（不在 host 的域 crate 禁令内）。
- 桌面：`commands/runtime.rs` Start/Stop 改调门面（错误码与 JSON 形状逐字不变）；`workbench.rs` 状态字段改 `Mutex<Option<nai_workbench_host::voice_recorder::Recorder>>`；`Cargo.toml` 移除 `nai-audio-cpal` 直连。
- 守卫：`commands/runtime.rs` 摘出例外清单（10 → 9 文件）；红线测试冻结值同步 10 → 9。桌面源码引用计数：`nai_audio_cpal` **0**、`nai_llm_openai` 35、`nai_foundation_sqlite` 6（合计 44 → 41）。

## 门控读数

| 门控 | 读数 |
|---|---|
| host 编译 + `--lib` | 23/0 |
| 桌面 `cargo check` / 单测 | 通过 / **79 passed / 0 failed / 6 ignored** |
| clippy（host 全目标、桌面全目标 `-D warnings`） | 0 |
| 改动文件 rustfmt | 通过 |
| 架构守卫 | 通过（38 命令 / 例外 **9** / 490 历史路径） |
| 红线自测 | 20/20 |
| 依赖边界 | 18 包 |
| 契约 / 平台 | 278/278、23/23 |
| ACC | `3 passed / 1 blocked / 30 pending` 未改 |
| OpenSpec | 207/0 |
| 凭据扫描 | 3,992 文件 0 诊断 |
| `git diff --check` | 干净 |

两份 `Cargo.lock` 同步（根 lock 增 host→audio-cpal 边；桌面 lock 移除直连条目、保留传递边）。

## 残余与未运行

- 残余：例外清单仍有 9 文件 41 处（`nai_llm_openai` 35、`nai_foundation_sqlite` 6）；`nai_foundation_sqlite` 的端口化按 ADR 0228 §决策 5 单独记账；双 lock 未合并；ADR 0226 的真实机器 warmup 场次、ADR 0225 的慢速工况复采仍遗留。
- 未运行：真实声卡上的语音录制（本机无声卡；设备枚举/start/stop 为硬件路径）、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 下一步

按清单顺序：`nai_llm_openai` 的 35 处（建议先切 TTS 设置/音色发现与 setup 解析这一簇，再切 FAQ 语义 + 凭据保险库），或先做 `nai_foundation_sqlite` 的端口设计草案；之后单 lock 合并。
