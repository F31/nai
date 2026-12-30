# 2026-12-30 ACC-V561-TTS-02 长句/数字/型号/英文缩写真机取证 run1

## 结论

**机器侧通过（5/5），听感待操作员复核；`ACC-V561-TTS-02` 保持 `pending`。** 本机 audiocpp CosyVoice3 对 5 条文本全部返回合法 WAV（PCM16 mono 24000Hz）、采样数高于 `nai-runtime-core::tts::minimum_samples` 时长下界（不截断）且不超过 `max_samples=480000`（20 s）；实际文本、音频（字节/样本/时长/哈希）、耗时（墙钟）已逐条落盘。判据中的「不明显错读」需人耳复核 5 段录音后才能登记 `passed`，本轮不代替操作员下结论。

## 执行环境与入口

- 时间：`2026-12-30T06:58:11Z`（本机 14:58）。
- 服务：`GET http://127.0.0.1:8080/health` → `{"status":"ok","backend":"cuda","models":1,"ui":true,"ui_management":false,"version":"dev"}`。
- 模型与协议：沿用生产口径 `POST /v1/audio/speech`，`{"model":"cosyvoice3","voice":"","language":"chinese","response_format":"wav"}`；输出 RIFF WAV，`fmt` 实测 `format=1`（PCM）、`channels=1`、`sampleRate=24000`、`bits=16`。
- 脚本：`node scripts/check-v561-tts02-longtext-real.mjs --out target-windows/tmp/acc-tts02-run1`（新增只读取证脚本，不改生产代码/契约/registry）。
- 证据目录（本机，不入库）：`target-windows/tmp/acc-tts02-run1/`，含 5 个 WAV、`metrics.json`。
- 校验口径（与 `crates/nai-runtime-core/src/tts.rs` 同式）：`minimum_samples = Σ(字母数字：CJK 6 / 其他 1) × 240`，`verify_duration` 要求 `samples > 0 && samples >= minimum_samples`；另校验 WAV 头与 `samples <= 480000`。

## 逐条实测（实际文本 / 音频 / 耗时）

| # | 类别 | 实际文本 | 字符数 | 字节 | 样本 | 音频时长 | 合成墙钟 | 时长下界 | 样本/下界 | SHA-256 前 16 位 |
|---|---|---|---|---|---|---|---:|---:|---:|---:|---:|---|
| 1 | 长句 | 各位观众晚上好，欢迎来到今天的直播间，今晚我们一起聊聊数字人技术和直播场景里的应用。 | 42 | 589484 | 294720 | 12280 ms | 2291 ms | 56160 | 5.25 | `1313b62e84e9e90e` |
| 2 | 数字 | 今年是2026年12月30日，室温23.5度，在线人数12345人，优惠价99元。 | 41 | 572204 | 286080 | 11920 ms | 1467 ms | 30240 | 9.46 | `fcf1d82326962694` |
| 3 | 型号 | 这台显卡是 RTX 4090，搭配 FlashHead Lite 和 CosyVoice3 模型，通过 USB 3.0 接口连接主机。 | 67 | 533804 | 266880 | 11120 ms | 1212 ms | 34320 | 7.78 | `ee6b87206c89345a` |
| 4 | 英文缩写 | 请打开 OBS，检查 GPU 占用和 AI 推理延迟，再把直播画面推流到抖音。 | 39 | 341804 | 170880 | 7120 ms | 757 ms | 35040 | 4.88 | `0783a62b073f0d34` |
| 5 | 综合长句 | 今天直播使用 RTX 4090 工作站，显存 24GB，运行 CosyVoice3 与 FlashHead Lite，请通过 OBS 窗口捕获推流，预计延迟低于 200 毫秒。 | 88 | 693164 | 346560 | 14440 ms | 1468 ms | 54240 | 6.39 | `704255ee51dc03a0` |

- 5/5 均 `formatOk=true`、`notTruncated=true`、`withinCap=true`；最长一条 14.44 s < 20 s 上限。
- 合成墙钟 757–2291 ms，远低于 `deadline_ms=30000`；未观测到 HTTP 非 200、空音频或超时。

## 待复核与边界

- **听感复核（阻塞 `passed`）**：请操作员依次试听 `target-windows/tmp/acc-tts02-run1/01-long-sentence.wav` 至 `05-mixed.wav`，确认长句不吞字、数字（2026/12/30、23.5、12345、99）、型号（RTX 4090、USB 3.0、FlashHead Lite、CosyVoice3）与缩写（OBS、GPU、AI、24GB）不明显错读；确认后可将 `ACC-V561-TTS-02` 登记 `passed`（证据：recording = 5 个 WAV，metrics = `metrics.json` + 本报告）。
- 本轮只取证 `ACC-V561-TTS-02`，`TTS-03`（取消/超时/旧音频阻断）与 `TTS-04`（缓存/预取）保持 `pending`。
- 未改生产代码、命令/权限、契约、OpenSpec 与 34 项 ACC 状态；`registry.yaml` 中 TTS-02 仍为 `pending`。
