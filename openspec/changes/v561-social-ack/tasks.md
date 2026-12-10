## 交付顺序

- [x] 1. bridge：SocialKind 扩展 Follow/Like{count}，直流摄取（去重/点赞合并/有界），
  next_follows/next_likes 拾取函数，单元测试。
- [x] 2. gift_thanks：Policy 扩展（follow/follow_secs/like/like_min/like_secs）+ 校验 +
  follow_answer/like_answer，单元测试。
- [x] 3. bin：auto_follow/auto_like 开关与在途停发、调度优先级（礼物>关注>进房>点赞）、
  PreviewFollow/PreviewLike 与确认复核、settle 回执映射、直连下放开进房/关注/点赞。
- [x] 4. UI：开关（直连可用）、设置卡扩展话术/窗口字段、列表状态标签。
- [x] 5. 验证：Windows bin 串行测试（64 通过 / 0 失败 / 3 ignored）、前端 typecheck/测试/
  Windows 侧 UI 构建；exe 已重建（20:19）。
- [ ] 6. 账本（plan/report）——已完成；真机点验（真实流字段摄取、空闲插入、设备完播、
  关闭停发）待操作员确认后归档。
