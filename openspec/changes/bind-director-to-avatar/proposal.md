# bind-director-to-avatar

## Why

P1 建立了单一播放许可与五态回执，P3 把互动候选接入同一许可，但 [V6.1 D03](../implement-v61-night-studio/specs/autonomous-live-director/spec.md) 的「音画共用」与总规格 P7 尚无实现：场控还不能调整肖像裁剪比例（`face_ratio` 写死为 2.0）；肖像、模型、运行环境或工作进程任一不足时，选择与激活只是静默 `applied=false` 或落到后续准备失败，场控没有稳定的资源阻断码；音画任务与播放许可之间没有绑定帧与设备时钟，停止或 epoch 变更后旧帧是否应被拒绝没有纯逻辑判据。按 [ADR 0210](../../../docs/adr/0210-v61-night-studio-director.md) 与总规格 P7，先建立纯逻辑的裁剪、资源阻断与音画共任务绑定，再接入宿主、场控视图与 UI04。

## What Changes

- 新增纯 Rust `v561_avatar_stage.rs`：`CropSetting` 裁剪比例（`1.5..=4.0`，与 worker 侧 `Config` 校验同界）与稳定错误码；`StageResources` 五项闭世界资源（模型、Wav2Vec2、运行环境、工作进程、肖像）按固定顺序返回首个阻断码；`AvatarStage` 把播放许可与帧/设备时钟 `VisualClock { round, epoch, request_sequence }` 一对一绑定，停止、撤权、终止或 epoch 递增后拒绝旧帧。
- `LiveDirector` 集成音画绑定：提交许可后允许 `bind_visual`；`settle` 终态、`set_muted`、`set_takeover`、`terminate`、`bump_epoch` 释放绑定；`accepts_visual` 仅接受当前未撤权且与绑定任务一致的时钟；绑定未释放时 `can_grant` 拒绝新许可。
- `v561_visual_settings` 增加裁剪设置持久化（`LivePortrait` 记录 `face_ratio`，缺省 2.0）与 `set_crop` 请求；`VisualView` 显式返回 `face_ratio` 与 `blocker`（首个资源阻断码）；`select_portrait`、`set_crop` 资源不足时 `applied=false` 并带阻断码；`apply` 资源不足时不覆盖已存设置并给出阻断码。
- 宿主 `default_config_for_portrait` 接受裁剪比例并写入 `avatar_config.face_ratio`；`enable_avatar` 前做资源预检，阻断时返回稳定阻断码不进入自动回复；音画回复确认分支把 `AvatarBinding` 的时钟绑定到已提交许可；场控视图暴露当前绑定的音画任务时钟。
- UI04/直播肖像面板增加裁剪比例控件与阻断提示；直播场控区显示当前绑定的音画任务。

## Capabilities

### New Capabilities
- avatar-stage — P7 场控肖像选择与裁剪、资源不足显式阻断、音画共任务绑定与旧帧拒绝

## Impact

仅改 `apps/workbench-desktop` 的场控/视觉设置模块、纯逻辑模块、宿主命令与 UI；不改协议、数据库版本、34 ACC 与 [V5.6.1 基线](../../../docs/design.md)。跨阶段约束见 `implement-v61-night-studio`，本包只定义 P7 细化增量。
