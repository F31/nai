# ADR 0232：S2 判据③——桌面并入根 workspace，单 `Cargo.lock` 收口

- 日期：2027-01-01
- 状态：已采纳
- 关系：完成 [ADR 0227](0227-desktop-adapter-redline.md) 的 S2 三判据（接 [ADR 0231](0231-shell-storage-engine-facade.md) 判据②收口）

## 背景

桌面 `apps/workbench-desktop` 因 Tauri 工程历史被 `exclude` 在根 workspace 外，自成独立 workspace，形成双 `Cargo.lock`：桌面树（tauri 系）与根树各自解析，同名依赖双版本分叉（如 `jiff` 0.2.38/0.2.46 并存），升级时两份 lock 人工同步、漂移无守卫。桌面自有空 `[workspace]` 段与两段镜像根的 profile 覆盖（sha2/nai-media-core，注释自述「mirror the root」）。

## 决策

1. **桌面并入根 workspace**：根 `members` 加 `apps/workbench-desktop`、删除 `exclude`；桌面删 `[workspace]` 段与镜像 profile 段（根已有同值覆盖，行为不变；桌面 debug 构建另自然获得根既有的 `nai-runtime-core`/`nai-foundation-sqlite` dev 覆盖——根 workspace 早已为实时路径定的决策，桌面本就该一致）。
2. **桌面补 `[package.metadata.nai] layer="app"`**：`xtask check-deps` 要求 workspace 每包声明 layer；app 层依赖无禁令（tauri 合法），桌面其余元数据保持字面值不做 workspace inheritance（最小 diff）。
3. **删除桌面 `Cargo.lock`**，根 lock 经一次在线重解析收编桌面树（614 包）；`cargo metadata --locked` 通过即 CI `--locked` 等价校验通过。
4. `default-members` 不含桌面：裸 `cargo test` 的行为与合并前一致（桌面此前也是独立 workspace，本就不在裸命令范围）。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 保持双 workspace、脚本同步两份 lock | cargo 不支持跨 workspace 共享 lock；人工同步正是本轮要消灭的漂移源 |
| 桌面 package 元数据改 workspace inheritance | 引入无行为收益的声明面改动（version/edition 等字面值本与根一致）；最小 diff 原则 |
| 桌面按 media 层标注 | 桌面是 Tauri 应用壳非媒体 worker；`layer_for_path` 推导亦归 apps/ → "app" |

## 后果

- S2 判据③达成：单一 `Cargo.lock`，双版本分叉随合并自然收敛；桌面 `--manifest-path` 门控命令（含 CI `--locked`）全部不变。
- `check-deps` 18 → 19 包；桌面首次纳入根 fmt 口径暴露 255 处既有遗留（合并前桌面从未被根 fmt 检查），按历史只读记录不修；本轮顺手修正上轮 `endpoint_path` 引入的 1 处格式（压缩 if 链）。
- 桌面 dev 构建的 `nai-runtime-core`/`nai-foundation-sqlite` 获得 opt-level=2（根既有覆盖，实时路径对齐）。
- 后续依赖变更只在根 lock 单处解析；桌面依赖升级与根树全局升级同流。
