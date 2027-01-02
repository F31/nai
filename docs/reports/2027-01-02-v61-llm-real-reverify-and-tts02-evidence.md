# 2027-01-02 V6.1 真实文本模型混答复验、TTS-02 长句取证与混合场就绪门禁

本轮为只读验证取证：不改生产代码、契约、命令面、权限表、前端与 34 ACC 状态。

## 1. 结果

| 项 | 结果 | 关键读数 |
| --- | --- | --- |
| 真机就绪门禁 `node scripts/check-real-device-readiness.mjs --seconds 8` | **BLOCKED** | TTS `8080/health ok cuda models=1`、试听/输出子程序齐备通过；`danmaku 8796 已监听但 8s 内无含 platform 的有效信封`，房间未开播或采集器静默 |
| `ACC-V561-TTS-02` 长句/数字/型号取证 `node scripts/check-tts-longtext-real.mjs --out target-windows/tmp/acc-tts02-real` | **passed=5/5** | 5 条 WAV + `metrics.json`：long-sentence 294720 样本/12280ms、numbers 286080/11920ms、model-names 266880/11120ms、abbreviations 170880/7120ms、mixed 346560/14440ms，`formatOk/notTruncated/withinCap` 全真 |
| 真实文本模型混答复验 `node scripts/check-p3-llm-real.mjs --out target-windows/tmp/v61-p3-llm-real-20270102` | **ok checks=30 failed=0**（48,586ms） | 激活模型 `agnes-3.0-flash`（`apihub.agnes-ai.com/v1`，deadline 15000）；`test_model_real` 2082ms；`chat.model_reply_spoken` samples=played=18119 且 `ReplyTiming={pending_ms:440,review_ms:2638,queue_ms:1,tts_pcm_ms:567,device_ms:1062,terminal_ms:1838}`；业务问句 `no_material` 不播；注入 `human_fallback` 不泄露；`stop` 后 18.7s 无晚到决策/播报；trial 语义命中 3200ms / 未命中 3161ms |
| TLS 建连实测（`apihub.agnes-ai.com:443` ×3） | 0.7–1.1s | 1138 / 748 / 727 ms，回到 3s 连接预算内（2027-01-01 为 1336/3266/2024 ms 越界） |

## 2. 边界

- LLM 复验载荷为脚本写入回环 TCP 的合成 v1 事件，**非真实平台评论、非 30 分钟混合场、非数字人场次**；当前激活模型是操作员配置的 `agnes-3.0-flash`（上一轮为 `agnes-2.5-flash`），本轮 30/30 通过只表示当前网络窗口下真实调用可用，不据一次恢复宣称账户侧 500 根治。
- TTS-02 只采集录音与耗时/时长下界指标，**听感（不吞字、不明显错读）需操作员复核 WAV 后确认**；`ACC-V561-TTS-02` 保持 pending，不升级。
- 30 分钟混合场被真实弹幕前置阻断：8796 端口监听但无含 `platform` 的有效信封（房间未开播或采集器静默），不以合成事件冒充；`orchestrate-live-interaction` 2.2 保持未勾。
- 证据目录 `target-windows/tmp/acc-tts02-real/` 与 `target-windows/tmp/v61-p3-llm-real-20270102/` 不入库。

## 3. 遗留

- 操作员开播并在窗口内发出约定评论后，方可启动 30 分钟混合场。
- TTS-02 录音听感复核；OBS/平台推流与 agnes-ai 账户侧 500 仍待操作员现场验收；34 ACC 保持 `3 passed / 1 blocked / 30 pending`。
