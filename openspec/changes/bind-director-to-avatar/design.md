# bind-director-to-avatar 设计

## Context

`v561_visual_settings` 已支持肖像导入、选择与激活，并生成 `avatar_config`，但裁剪比例固定 `2.0`，资源检查只在「检查/保存并应用」时列出四项且不约束选择与裁剪操作；`v561_live_director.rs` 提供单一播放许可与五态回执，但音画任务的帧与设备时钟（`round`/`epoch`/`request_sequence`）没有与许可绑定，停止或 epoch 变更后旧帧是否应被拒绝没有纯逻辑判据。P7 在两者之间补上「场控肖像选择与裁剪、资源不足显式阻断、单任务驱动音画」。

## Goals / Non-Goals

- 目标：`face_ratio` 裁剪设置与持久化、五项资源闭世界与稳定阻断码、音画许可与 `VisualClock` 一对一绑定、停止/撤权/终止/epoch 变更后拒绝旧帧、宿主与 UI04 显式展示阻断与绑定。
- 非目标：真实 GPU/显存阈值估算、真实设备时钟漂移测量、平台推流、模型或 worker 改造；不改 34 ACC 与数据库版本。

## Decisions

1. **纯逻辑与宿主分离**：`v561_avatar_stage.rs` 只依赖 `std::` 与 `serde`，定义裁剪比例、五项资源与绑定状态机；宿主负责文件系统/设置/sqlite 读写并与 `LiveDirector` 接线。测试用内存状态，不启动 worker 或模型。
2. **裁剪边界单一来源**：`CropSetting::new` 校验有限值且在 `[1.5, 4.0]`（与 `v561_avatar_worker::Config` 的 `face_ratio` 校验一致），非法值返回 `PORTRAIT_CROP_INVALID`；`default_config_for_portrait` 只接受已校验的 `CropSetting` 并写入 `avatar_config.face_ratio`，不再硬编码。
3. **五项资源闭世界与固定顺序**：`StageResources` 依次检查模型权重、Wav2Vec2、运行环境（`DEFAULT_ASSETS_MISSING`/`PYTHON_*`）、视频工作进程与肖像（路径、格式、大小、哈希）；`blocker()` 返回首个缺失项的稳定码，全通过返回 `None`。`set_*`（选择肖像/裁剪）与 `apply` 在阻断时返回该码，且 `applied=false`，不静默成功；`apply` 资源不全时保留原有设置。
4. **音画共任务绑定**：`AvatarStage` 持有 `Option<(permit_id, VisualClock)>`；`round == 0` 视为无有效画面轮次并拒绝绑定；同一许可同一时钟重复绑定幂等，同一许可不同时钟或不同许可已绑定时拒绝；`accepts(epoch, clock)` 只在时钟与绑定完全一致且 epoch 匹配时接受。
5. **与 LiveDirector 的撤销一致**：`LiveDirector` 内嵌 `AvatarStage`；`revoke_active`（静音、接管、终止、epoch 递增）与 `settle` 终态（Partial/Unknown/Complete/样本不足）都释放绑定，使停止后旧帧一律被拒绝；`can_grant` 在绑定未清时返回 `SlotBusy`。`bind_visual` 要求许可存在且 `permit.epoch == clock.epoch`，否则返回 `StalePermit`/`NoPermit`。
6. **宿主接线**：`enable_avatar` 在原有 `AvatarBinding::capture` 前调用资源阻断检查，缺失时返回阻断码且不设置 `avatar_round`、不进入自动回复；音画回复确认分支在 `commit_grant` 后把 `AvatarBinding` 转为 `VisualClock` 绑定，失败则撤销本次提交并返回显式错误；`LiveInboxView` 暴露当前绑定任务的时钟。
7. **无向前兼容迁移**：`LivePortrait` 设置新增 `face_ratio` 字段，旧记录缺省按 `2.0` 解释；`set_crop` 与 `select_portrait` 都返回完整 `VisualView` 供 UI 与场控读取阻断状态。

## Risks / Trade-offs

资源阻断只检查路径/文件/运行时存在性，不探测显存与内存余量，真实显存不足仍由准备阶段的 `CUDA_MEMORY_EXHAUSTED` 等既有错误承担；本轮不引入新的硬件探测。真实插播、归位、静音与画面丢失需在操作员场次验证，虚拟时钟与注入资源仅证明状态机判据，不升级为真机验收。

## Migration Plan

不保留兼容层。回退只需断开宿主命令接线、恢复 `face_ratio` 常量与移除 UI04 控件；已保存的 `LivePortrait` 记录与既有配置不删除。
