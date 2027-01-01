# 报告：S2 判据③——桌面并入根 workspace，单 `Cargo.lock` 收口（2027-01-01）

对应 [ADR 0232](../adr/0232-single-cargo-lock-workspace-merge.md)。S2 三判据的最后一项，本轮完成后 **S2 收口全部达成**。

## 实施

- 根 `Cargo.toml`：`members` 加 `apps/workbench-desktop`，删除 `exclude`（`default-members` 不含桌面，裸 `cargo test` 行为不变）。
- 桌面 `Cargo.toml`：删空 `[workspace]` 段与镜像 profile 段（sha2/nai-media-core，根已有同值覆盖）；补 `[package.metadata.nai] layer="app"`（`xtask check-deps` 硬要求）；其余元数据保持字面值。
- 删除 `apps/workbench-desktop/Cargo.lock`；根 lock 一次在线重解析收编桌面树（515 → **614** 包，tauri 系全量并入，`jiff` 等双版本分叉收敛）。
- 顺手修正上轮 `endpoint_path` 引入的 1 处格式（`faq/semantic.rs:155` if 链压缩为单行）。

## 判据状态

| S2 判据 | 状态 |
|---|---|
| ① studio 零 `nai_workbench_host` 引用 | ✅（ADR 0227 轮） |
| ② 桌面零五底层 crate 直连 | ✅（ADR 0231 轮，例外清单 0） |
| ③ 单 `Cargo.lock` | ✅（本轮） |

## 门控读数

| 门控 | 读数 |
|---|---|
| `cargo metadata --locked` | 通过（CI `--locked` 等价校验） |
| 桌面 `cargo check` / 单测 | 通过 / **79/0/6**（沿用原 `--manifest-path` 门控命令） |
| 桌面 clippy | 0 |
| 依赖边界 | **19 包**（桌面 layer="app" 生效，tauri 声明合法） |
| 架构守卫 | 通过（38 命令 / 例外 0 / 490 历史路径） |
| 红线自测 | 20/20 |
| workflow 契约 | 14/14（CI `manifest-path --locked` 断言不变） |
| ACC | `3 passed / 1 blocked / 30 pending` 未改 |
| OpenSpec | 207/0 |
| 凭据扫描 | 4,003 文件 0 诊断 |
| frontend-gate | 通过 |
| `git diff --check` | 干净 |

rustfmt：桌面首次纳入根 fmt 口径，暴露 **255 处既有遗留**（合并前桌面从未被根 fmt 检查；与 HEAD 一致，历史只读记录不修），本轮引入的 1 处已修。

## 残余与未运行

- 残余：桌面 fmt 255 处既有遗留（可另开清理轮一次性 `cargo fmt`）；存储 trait 端口化（新账）。
- 未运行：`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。CI `--locked` 构建待下一次流水线验证（本地已做 `metadata --locked` 等价校验）。

## 下一步

S2 收口复核（三判据已齐，向台账登记完成状态）；可选清理轮：桌面 255 处 fmt 遗留一次性收敛。
