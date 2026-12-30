# audio.cpp 正式目录部署与启动（2026-12-08）

## 结论

已把 audio.cpp 程序、CosyVoice3 Q8 与 Qwen3-TTS Base Q8 两个模型从 `/root` 临时实验目录
复制到**不受缓存清理影响的正式路径**，并从正式目录启动 CosyVoice3 服务占用生产端口 50000。
原件保留作备份。服务 health `ok/cuda/models=1`，真实合成 HTTP 200 / 86444 B / 1.44 s。

**重要接口差异（未解决）**：nai 客户端 `adapters/llm-openai/src/cosyvoice.rs` 硬性要求
endpoint path 为 `/inference_zero_shot`（第 123、222 行两处校验），而 audio.cpp 提供的是
`/v1/audio/speech`。当前 50000 上跑的 audio.cpp 对 `/health` 正常响应，但 nai 现有合成调用会 404。
这是本次部署的**已知阻断项**，见第 5 节。

## 1. 正式目录布局

| 内容 | 正式路径 | 大小 | sha256 |
|---|---|---:|---|
| server / cli 二进制 | `/opt/audiocpp/bin/audiocpp_server`、`audiocpp_cli` | 250 MB / 230 MB | — |
| 参考音 | `/opt/audiocpp/assets/voice-only-reference.wav` | 98 KB | — |
| 服务配置 | `/opt/audiocpp/config/cosyvoice3.json`、`qwen3.json` | — | — |
| 启动脚本 | `/opt/audiocpp/start-cosyvoice3.sh`、`start-qwen3.sh` | — | — |
| CosyVoice3 模型 | `/root/models/audio-cpp/CosyVoice3-GGUF/cosyvoice3-q8_0.gguf` | 2.2 G | `d13bd731…c983133` |
| Qwen3-TTS 模型 | `/root/models/audio-cpp/Qwen3-TTS-12Hz-0.6B-Base-GGUF/qwen3-tts-12hz-0.6b-base-q8_0.gguf` | 1.9 G | `c7d0e6c9…2cce637` |

- 模型根 `/root/models` 已被另一个 Qwen3.6 LLM 项目占用（含 mmproj-* GGUF、README），
  故 audio.cpp 模型放在其下 `audio-cpp/` 子目录，**未改动任何既有文件**。
- 备份原件保留：`/root/audio-cpp-v097`（2.4 G，源码+build）、`/root/audio-cpp-models`（8.0 G，
  含 2.2 G 下载分片）。确认正式副本稳定后可自行清理备份以回收约 10 G。
- `/root/models` 与 `/opt/audiocpp` 均非临时缓存目录，不受 `target-windows/` 类清理影响。

## 2. 服务状态

- 启动命令：`bash /opt/audiocpp/start-cosyvoice3.sh`（内部 `exec audiocpp_server --config /opt/audiocpp/config/cosyvoice3.json`，注入 `PATH=/usr/local/cuda/bin`）。
- `POST /v1/audio/speech`：HTTP 200，86444 B，1.439 s；WAV 头 RIFF/WAVE / 24000 Hz / 16 bit / mono。
- 常驻进程 RSS ≈ 1.09 GiB，GPU 显存 ≈ 1770 MiB。
- 原 Docker 容器 `cosyvoice3-api` 处于 `Exited (137)`（上一轮用户指令停止），未删除，
  `docker start cosyvoice3-api` 可随时恢复旧接口服务。
- Qwen3 配置与模型已入库，**未启动**（避免与 CosyVoice3 抢占同一 GPU/端口）；
  需要时执行 `bash /opt/audiocpp/start-qwen3.sh`（监听 50004）。

## 3. 为什么先占 50000

用户指令为「存放为生产正式目录并启动」，原容器已按上一轮指令停止、50000 已空出，故 audio.cpp 接管该端口。
但见第 5 节接口冲突——**这不代表 nai 现有链路已恢复**。

## 4. 复现与回滚

```bash
# 启动正式服务
bash /opt/audiocpp/start-cosyvoice3.sh
# 健康检查
curl -s http://127.0.0.1:50000/health
# 合成验证
curl -s http://127.0.0.1:50000/v1/audio/speech -H 'Content-Type: application/json' \
  -d '{"model":"cosyvoice3","input":"这是第一句。","voice_ref":"/opt/audiocpp/assets/voice-only-reference.wav","reference_text":"你好，这是数字人直播。"}' -o /tmp/out.wav

# 回滚到原容器（恢复 /inference_zero_shot 接口）
# 先停 audio.cpp，再：
docker start cosyvoice3-api
```

## 5. 未闭环 / 阻断项

1. **接口不匹配（阻断）**：`/v1/audio/speech` vs `/inference_zero_shot`。
   两条路：改 nai 适配器支持新接口并放宽 path 校验；或在 audio.cpp 前加一层路径/参数转换代理。
   均未做，本轮不动 tracked 源码。
2. 未做真人听感、音色身份、completion receipt 对接、并发/取消/限额、长稳。
3. 备份目录约 10 G 尚未清理（保留以防正式副本验证不充分）。
4. 34 ACC、V5.6.1/V6.0 基线未改动；本轮未提交。
