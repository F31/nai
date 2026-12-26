## ADDED Requirements

### Requirement: P7 场控肖像裁剪设置
系统 MUST 持久化场控选择的肖像与裁剪比例 `face_ratio`，裁剪比例 MUST 限制在 `[1.5, 4.0]` 的有限数值内；非法裁剪 MUST 被拒绝并返回稳定错误码，不得写入配置或生成新的 `avatar_config`。生成的 `avatar_config.face_ratio` MUST 来自已校验的裁剪设置而非固定常量。

#### Scenario: 裁剪保存与回读
- **WHEN** 操作员设置合法裁剪比例（含 `1.5` 与 `4.0` 边界）并重新打开工作台
- **THEN** 选择记录包含该比例且读回一致，生成或激活的 `avatar_config` 使用同一比例

#### Scenario: 非法裁剪被拒绝
- **WHEN** 裁剪比例小于 `1.5`、大于 `4.0` 或为 `NaN`/无穷
- **THEN** 返回 `PORTRAIT_CROP_INVALID`，已保存的记录与配置保持不变

### Requirement: P7 资源不足显式阻断
系统 MUST 按固定顺序检查模型权重、Wav2Vec2、运行环境、视频工作进程与肖像五项资源，任一不足 MUST 给出稳定阻断码；选择肖像、设置裁剪与保存应用在资源不足时 MUST NOT 报告已应用，且 MUST NOT 覆盖既有配置或进入音画自动回复。

#### Scenario: 缺项阻断并给出首个阻断码
- **WHEN** 模型权重缺失，或模型存在但运行环境、工作进程或肖像不可用
- **THEN** 场控视图返回对应首个阻断码且 `applied=false`，音画自动回复启动被同一阻断码拒绝

#### Scenario: 五项齐备才激活
- **WHEN** 五项资源全部通过
- **THEN** 选择肖像或设置裁剪可激活并生成 `avatar_config`，场控视图不返回阻断码

### Requirement: D03 音画共任务与旧帧拒绝
系统 MUST 将音画播放许可与帧/设备时钟 `{ round, epoch, request_sequence }` 一对一绑定；仅同一许可、同一时钟且 epoch 未变更时接受帧；停止、撤权、接管、终止、epoch 递增或任务终结后 MUST 拒绝旧帧与旧音频，且绑定未释放时 MUST NOT 授予新许可。

#### Scenario: 同任务接受且旧时钟拒绝
- **WHEN** 许可提交后绑定有效 `round` 的时钟并再次核对同一时钟
- **THEN** 时钟被接受；来自不同 `round`、不同 `request_sequence` 或旧 `epoch` 的帧被拒绝

#### Scenario: 停止或撤权后拒绝旧帧
- **WHEN** 活跃音画任务被静音、接管、终止、递增 epoch 或收到终态回执
- **THEN** 绑定被释放，原时钟帧被拒绝，后续新许可可重新绑定
