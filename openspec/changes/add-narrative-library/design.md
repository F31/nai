# add-narrative-library 设计

## Context

`apps/workbench-desktop/src/bin/v561_voice_workbench.rs` 的 `Narration` 仅持有 `sentences / next / current / failure`，由 `begin_audio_live` 从手输文本初始化并循环播放；`advance_narration` 已通过 `v561_live_director.rs` 申请单一许可并结算 `PlaybackState`。`v561_video_library/mod.rs` 已示范目录引用与受限扫描，但视频库不处理正文、授权、轮次与断点。

## Goals / Non-Goals

- 目标：纯 Rust 授权内容库 + 最小断点；接上既有导演许可与设备回执；提供可复核的目录失效、同文多路径、随机轮次、撤权、耗尽与回滚单测。
- 非目标：AI 创作、剧情投票、跨场观众记忆、平台外发、FlashHead 视频；不更改 34 ACC、协议与数据库版本。

## Decisions

1. **模块边界与依赖倒置**：新增 `apps/workbench-desktop/src/bin/v561_narrative_library.rs`。核心状态机只依赖 `LibraryStore` trait（`load` / `save_if_revision` / `rollback`）与 `std::fs` 抽象，不引用 Tauri、设备句柄、模型或 SQLite 类型；生产适配器将 trait 绑定到 `V561DataRoot` 的 workbench setting CAS。
2. **归一化内容身份**：正文按 Unicode 空白折叠与首尾修整后计算 SHA-256 前 16 字节十六进制作为 `ContentId`；同正文多路径合并为一个可播条目，`sources` 记录全部路径。版本 = 文件长度 + 修改时间毫秒 + 正文哈希，用于预取前复检。
3. **状态单源与持久化**：新增 `V561WorkbenchSetting::NarrativeLibrary`（键 `workbench.narrative_library`），JSON 带 `schema_version = 1`、`revision`、`previous`（上一份已验证快照）、`references`、`entries`、`history`、`round`、`used_in_round` 与 `checkpoint`。通过 `compare_workbench_setting` 的 CAS 写避免并发覆盖。
4. **选择策略与耗尽**：`Sequential`、`RandomWithoutReplacement`、`InterestWeighted`（以配置 `weight` 做加权无放回）；`OnExhaustion::Rotate` 递增轮次并清空已播，`OnExhaustion::End` 返回 `NARRATIVE_EXHAUSTED` 有界收尾。选择使用单调毫秒与确定性伪随机种子，便于虚拟时钟复现。
5. **最小断点与回执耦合**：`Checkpoint` 记录 `content_id / version / round / sentence_index / pending`；宿主要在 `PlaybackState::Complete` 时调用 `commit_sentence`，此时同一 CAS 事务更新断点与播放历史；`Partial` 只更新诊断，`Unknown` 设 `unknown_position` 禁止自动续播。
6. **宿主接线**：`Narration` 增加 `program: Option<ProgramCursor>`；新增 `v561_narrative_library(Request)` 与 `v561_live_begin_library(Config)` Tauri 命令。原 `v561_live_begin_audio(text)` 行为保持不变，所有既有一致性测试与真机清单继续有效。

## Risks / Trade-offs

扫描上限沿用视频库的保守值并增加正文 2 MiB 单文件上限，避免大文件拖慢 UI；内容身份基于正文而非文件名，源文件改写会生成新身份并保留旧播放历史，因此授权复检能以版本不匹配撤销预取。无向前兼容：旧版无该设置键即视为空库，不导入旧配置。

## Migration Plan

新增一个 workbench setting 键，不改表结构与 schema 版本，备份与 journal 沿用 `V561DataRoot` 机制。切换在空闲且无播放许可时进行；回滚先停播撤权，再以 `rollback()` 恢复上一份快照，保留新增事实与复盘；验证恢复后方可重新启用。
