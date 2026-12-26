## 1. 互动候选许可归一
- [x] 1.1 将 `advance_auto_social`、`dispatch_review` 与 `advance_smart_review` 的出声申请接入 `LiveDirector::can_grant` / `commit_grant` / `settle`，保留桥筛选、冷却与规则守门唯一落点。
- [x] 1.2 增补虚拟时钟与宿主单测：社交/回复争用、30 秒保护期来件、部分播放与撤权、迟到结果与旧 epoch 零出声、句末插播 `Complete` 准确归位。

## 2. 回归与真机证据
- [x] 2.1 运行 clippy、桌面串行回归、`--smoke`、OpenSpec 全量校验与 34 ACC 检查，记录读数。
- [ ] 2.2 完成获准本机 30 分钟真实混合场证据（随机讲述、真实评论、句末插播、设备完播、准确归位、停止与复盘）；无真实评论时保持待验证，不勾选归档。
