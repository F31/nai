## ADDED Requirements

### Requirement: 已确认 FAQ 草稿与发布

工作台 SHALL 将 FAQ 草稿和当前发布版本独立保存在同一 SQLite 配置项，运营者可在知识库设置编辑问题及答案。正式 Harness SHALL 只使用已发布版本。发布操作 SHALL 按现行资料修订递增，并拒绝覆盖其他窗口已更新的编辑。

#### Scenario: 保存后发布一条修订

- **WHEN** 操作员保存草稿并显式发布
- **THEN** 草稿应在重开时可读取，Harness SHALL 只在发布成功后使用新的资料修订。

#### Scenario: 使用中的场次

- **WHEN** 直播播放、弹幕接收或私有语音正在运行
- **THEN** 工作台 SHALL 允许保存草稿，并在输出停止前拒绝更换当前发布资料。
