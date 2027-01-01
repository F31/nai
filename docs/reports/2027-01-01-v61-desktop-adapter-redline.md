# 报告：S2 桌面适配器直连红线与例外清单冻结（2027-01-01）

对应 [ADR 0227](../adr/0227-desktop-adapter-redline.md)。本轮是 S2 依赖倒置收口的第一步（绞杀者顺序：先红线、再逐块迁移）。

## 只读分析读数（`main` @ `100cbca`）

| 判据 | 现状 |
|---|---|
| studio 零 `nai_workbench_host` | 已达成（源码与 `Cargo.toml` 零引用），守卫 `FORBIDDEN_STUDIO_HOST_*`（ADR 0213）已在岗 |
| 桌面五 crate 直连 | 10 个文件 44 处：`nai_llm_openai` 35（`faq/semantic.rs` LLM 运行与凭据保险库、`tts_settings` 的 `ProviderSpec`/`discover`/`list_voices`、`setup.rs` 的 `cosyvoice::Config`、`voice_library` 的 audiocpp 健康/音色）、`nai_foundation_sqlite` 6（`workbench_store::{DataRoot, WorkbenchSetting}`，7 个文件）、`nai_audio_cpal` 3（`commands/runtime.rs` 麦克风枚举/录制、`workbench.rs` 的 `Recorder` 状态）；`nai_avatar_2d`/`nai_plugin_sdk` 0 处（crate 已删，保留禁令防改名回归） |
| 单 `Cargo.lock` | 双 lock 现状不变，单独记账 |

关键结构事实：`nai-workbench-host` 只依赖 `nai-contracts`/`nai-studio`，不是上述功能的封装点；收口需为 FAQ 语义、TTS 设置、workbench 存储、麦克风录制各设计端口，逐块迁移。

## 实施

- `scripts/check-workbench-architecture.mjs`（+59/−1）：`DESKTOP_FORBIDDEN_ADAPTER_CODE`（5 正则）、`DESKTOP_ADAPTER_EXCEPTIONS`（10 文件冻结）、`desktopAdapterErrors`（违规报错 + 失效例外强制摘除）、接入主流程与 summary（`例外 10 个，只减不增`）。
- `tests/acceptance/workbench-architecture.test.cjs`（+44/−0）：3 条红线测试（违规/注释豁免、例外热度与规模冻结 10/5、真实仓库桌面源码零额外违规）。

## 门控读数

| 门控 | 读数 |
|---|---|
| 架构守卫 | 通过：38 命令、桌面适配器红线（例外 10）、490 历史路径 |
| 红线自测 | `tests/acceptance/workbench-architecture.test.cjs` **20/20**（+3） |
| 契约 / 平台 | 278/278、23/23 |
| ACC | `3 passed / 1 blocked / 30 pending` 未改（34 项） |
| OpenSpec | 207/0 |
| 依赖边界 | 18 包 |
| 前端门控 | 通过 |
| 凭据扫描 | `cargo xtask check --secrets` 0 诊断 |
| `git diff --check` | 干净 |

本轮无 Rust 改动，未重跑 Rust 测试套件。

## 残余与未运行

- 残余：44 处直连未收口（S2 桌面判据未完成）；双 lock 未合并；`streaming` 投递相关的既有残余见 ADR 0224/0226。
- 未运行：Rust 套件（无 Rust 改动）、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。
- 未做：真实机器 warmup 场次（ADR 0226 遗留）、慢速工况定向复采（ADR 0225 遗留）。

## 下一步

按例外清单逐块摘除（建议顺序：`nai_foundation_sqlite` 6 处类型导入 → `nai_audio_cpal` 3 处 → `nai_llm_openai` 35 处），每摘一个文件清单减一；之后单 lock 合并。
