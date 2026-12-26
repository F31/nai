## 1. 场控肖像裁剪、资源阻断与音画绑定纯逻辑
- [x] 1.1 新增纯 Rust `v561_avatar_stage.rs`：`CropSetting` 范围与稳定错误码、`StageResources` 五项闭世界固定顺序阻断码、`AvatarStage` 播放许可与 `VisualClock{round,epoch,request_sequence}` 一对一绑定与旧帧拒绝。
- [x] 1.2 `LiveDirector` 集成音画绑定：`bind_visual`/`accepts_visual`/`bound_visual`；撤权、终止、epoch 递增与 `settle` 终态释放绑定；绑定未清时拒绝新许可；虚拟时钟单测覆盖旧帧与旧 epoch。

## 2. 宿主接线、设置持久化、场控视图与 UI04
- [x] 2.1 宿主 `default_config_for_portrait` 接受裁剪比例并写入 `avatar_config.face_ratio`；`v561_visual_settings` 增加 `set_crop` 与 `face_ratio`/`blocker` 字段及资源阻断；`enable_avatar` 阻断与音画确认分支绑定时钟；场控视图暴露绑定任务；UI04 增加裁剪控件与阻断提示并展示绑定任务。
- [x] 2.2 运行 clippy、桌面串行回归、`--smoke`、前端检查与构建、schema、secrets、OpenSpec 全量校验与 34 ACC 检查。
- [ ] 2.3 获准本机场次验证真实插播、归位、静音、画面丢失与旧 epoch 拒绝，保留帧序列和采样时钟；无真实证据时保持待验证，不勾选归档。
