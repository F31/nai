# WSL audio.cpp / CosyVoice3 有界部署探针（2026-12-07）

> 实验轨结论，不升级 V5.6.1/V6.0 基线，不改动 34 ACC，不替换生产 50000 服务。
> 本文只记录本机实测配置、命令、数据与边界；未做真人听感、音色身份或长稳验收。

## 1. 环境与固定版本

- WSL：Ubuntu 24.04.4 LTS；GCC 13.3.0；CMake 3.28.3；CUDA 13.3（`nvcc` 在 `/usr/local/cuda/bin`）。
- GPU：RTX 5090 Laptop，24463 MiB；实验前生产容器独占约 3954 MiB，GPU 利用率 0%。
- 参考音：`target-windows/v60-console-startup-smoke/cache/voice-only-reference.wav`（PCM16 / mono / 24000 Hz），与当前容器 A/B 共用。
- audio.cpp：固定 tag `v0.9.7`。源码树 6509 文件 / 247202877 字节，全部经 GitHub raw 并发拉取，零失败。
- 模型：`cosyvoice3_q8_0`，2257658336 字节，sha256 `d13bd731ead92d6d514d5749d9b59ea1b3ae735569fa46978250caaf5c983133`，与 HuggingFace 声明一致。

## 2. 部署与启动

构建命令（4 分 12 秒，`BUILD_RC=0`）：

```bash
cd /root/audio-cpp-v097
export PATH=/usr/local/cuda/bin:$PATH
bash scripts/build_linux.sh \
  --deployment-build --backend cuda --cuda-arch native \
  --model-set custom --models cosyvoice3 \
  --target audiocpp_cli --target audiocpp_server
```

服务配置：`E:/projects/nai/target-windows/audiocpp-server.json`，监听 `127.0.0.1:50002`，`backend=cuda`、`device=0`、`threads=4`、`max_loaded_models=1`、`lazy_load=false`，注册 `cosyvoice3` 并配置 `default_voice_preset`。`/health` 返回 `status=ok, backend=cuda, models=1`；`/v1/models` 显示 `loaded=true`。

请求使用 `POST /v1/audio/speech`，字段 `model/input/voice_ref/reference_text/options`。`options.template_name=zero_shot`、`options.num_inference_steps=10`。服务在实验结束后已停止；生产 50000 全程保持 `ok/idle`。

## 3. 短句 A/B（同文本、同参考音、各 10 次）

文本：`这是第一句。`；容器参考文本 `你好，这是数字人直播。<|endofprompt|>`，audio.cpp 侧去掉结束标记。

| 指标 | audio.cpp v0.9.7 HTTP（热态） | 当前 WSL 容器（热态） |
|---|---:|---:|
| 成功次数 | 10/10 | 10/10 `eos_verified=true`、`model_calls=1` |
| 整体响应耗时 | 0.251–0.477 s（首次 1.618 s） | 首块 PCM 1.177–2.202 s；完成 1.230–4.119 s |
| 输出长度 | 固定 86444 B ≈ 1800 ms / 43200 samples | 16320–115200 samples ≈ 680–4800 ms |
| 输出方差 | 10 次字节数完全一致 | 样本数 7 倍波动 |

CLI 同一句的 `--metrics`：热会话 `session.wall_ms` 536.8–685.8 ms，`audio_duration_ms=1800`，RTF 0.298–0.381；完整进程 wall 4.25–6.42 s（含模型加载）。

## 4. 长句 A/B（同文本、各 3 次）

文本：`你好，欢迎来到数字人直播间。今天我们会一起讨论三个话题：第一，最近一周的行业变化；第二，用户最关心的两个问题；第三，接下来需要完成的几项工作。`

| 指标 | audio.cpp HTTP | 当前容器 HTTP |
|---|---:|---:|
| 耗时 | 1.438–1.557 s | 10.809–13.591 s |
| 输出字节 | 718124 B（约 14.96 s 音频） | 668160–873600 B（13.92–18.20 s） |
| 稳定性 | 3 次字节数一致 | 输出长度随请求变化 |

容器侧 `v561_avatar_input_probe` 有 `max_samples <= 144000`（6 秒）硬上限，长句触发 `WORKBENCH_ERROR_RESOURCE_EXHAUSTED`；改用直接 POST `/inference_zero_shot` 测量，未放宽探针断言。

## 5. 资源占用

- audio.cpp CLI 单次：`Maximum resident set size` 1499012 KiB（约 1.43 GiB）；`nvidia-smi` 200 ms 采样峰值 1984 MiB。
- audio.cpp 常驻服务：RSS 1586504 KiB（约 1.51 GiB）；服务运行时总显存 6099 MiB，停止后回到 3954 MiB ⇒ 增量约 2145 MiB。
- 当前容器：`docker stats` RSS 4.33–4.36 GiB / 15.33 GiB（约 28%）；容器侧 GPU 约 3954 MiB。
- 机器侧进程从 WSL + Docker + Python/PyTorch 变为单个 C++ 服务，部署面和常驻内存明显缩小。

## 6. 判断与边界

**可以确认：** 在本机同句对照下，audio.cpp 的短句热态延迟、长句吞吐、输出长度确定性和常驻内存都显著优于当前容器，且幅度远超 ADR 0203 的 5% 噪声线。Q8 模型在 v0.9.7 上无需额外 `cosyvoice3.*` 调参即可工作。

**不能据此确认：**

- `/v1/audio/speech` 返回完整 WAV，CosyVoice3 未标注 `Stream`；现有「越过地板即交付」的首声策略需要重新设计服务端回执与分块。
- 未做真人听感、说话人身份、音色相似度、字幕/口型同步或 30 分钟/长稳验收。
- 未验证取消、GPU 停止、并发、限额、`samples`/hash/completion receipt 与 `nai.cosyvoice.completion.v1` 契约的对应关系。
- 实验目录在 `/root`，不在 git 仓库；模型与构建产物均未纳入版本管理。

## 7. 复现路径

源码/模型下载与断点续传脚本、构建脚本、服务配置和 A/B 脚本均留在 `E:/projects/nai/target-windows/`（`audiocpp-*.py|sh`、`cosy-*.sh`、`audiocpp-server.json`、`audiocpp-request.json`），未提交。按以下顺序可用：

1. `audiocpp-fetch.py`：按 tag `v0.9.7` 拉取源码树。
2. `audiocpp-model-fetch.py`：16 段下载并校验 sha256；失败前缀会被保留用于续传。
3. `audiocpp-build.sh`：构建 `audiocpp_cli` 与 `audiocpp_server`。
4. `audiocpp-server.sh` + `audiocpp-http-ab.sh` / `audiocpp-long-ab.sh`：启动服务并计时。

本轮未修改 tracked 源码、未提交、未推送；生产容器和服务健康未受影响。
