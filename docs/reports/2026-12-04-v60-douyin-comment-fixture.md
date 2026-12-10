# V6.0 抖音评论离线准备

优先核查直播伴侣的直播互动工具。官方指南提供 `OPEN_LIVE_DATA` 事件及评论订阅能力，应用需要单独取得评论互动数据权限。[官方开发指南](https://developer.open-douyin.com/docs/resource/zh-CN/live-interactive-tools/development/tutorial/live-tool-guide)

运行 `node scripts/v60-douyin-comment-fixture.mjs <合成批次文件>` 可提取评论。消息和参与者编号使用 `fixture-` 前缀，输入最多 64 KiB 与 64 条，单条正文最多 256 字符。批内去重并剔除头像、昵称、礼物和点赞。工具只产生离线演练事件形状。

真实订阅前需要核验目标应用可获准的评论范围、测试房间身份、生成语音入场权限和 SDK 实际回调。连接代次及跨批幂等仍由正式适配器处理。未连接平台、未调用模型或音频。

工作台「自动回复演练 → 抖音合成评论回放」可粘贴工具输出的数组。回放共用原生 FAQ 规则，显示命中、同人追问、异人澄清、转人工及重复跳过。批次内的假定确认只用于回放，批次之间不共享主题或去重状态。

同一入口也接受连接场景。示例中评论在断线后到达，将显示「连接已断开」。

```json
{"steps":[
  {"action":"connect","room":"fixture-room","generation":1},
  {"action":"disconnect","generation":1},
  {"action":"comment","room":"fixture-room","generation":1,"event":{
    "source":"douyin_companion_fixture","eventId":"fixture-1",
    "participant":"fixture-a","sentAtMs":1711939362000,"text":"容量是多少？"
  }}
]}
```

重连使用递增代次。模拟回放会清除上一连接的参与者主题，同房消息在本次回放内继续去重。换房、断线与旧代次各自显示跳过原因。该证据仅覆盖合成场景。
