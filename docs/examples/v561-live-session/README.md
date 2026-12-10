# Windows 音画会话 JSON 配置指南

## 直接使用自动配置

打开「设置 → 模型 → 视频模型」，点「自动配置本机音画」或「选择已授权肖像并配置」。程序会生成配置并加载当前会话，不需要手写 JSON。默认数据根是 `%LOCALAPPDATA%\nai-v561`，会话文件位于其下的 `cache\live-session.json`。通过 `--data-root` 指定过数据根时，打开对应数据根下的 `cache\live-session.json`。将生成文件复制到其他位置编辑，可避免再次自动配置时覆盖手改内容。

## 从示例创建配置

1. 将 [live-session.example.json](live-session.example.json) 保存为 `E:/NAI/config/live-session.json`。
2. 将 [avatar.example.json](avatar.example.json) 保存为 `E:/NAI/config/avatar.json`，替换 Python、模型、脚本和肖像路径。提前创建配置中的 `temp_dir`。
3. 根据本机语音服务，将 [CosyVoice 示例](tts-cosyvoice.example.json) 或 [Qwen3-TTS 示例](tts-qwen.example.json) 保存为 `E:/NAI/config/tts.json`。CosyVoice 填写参考 WAV 及其对应文本并保留 `<|endofprompt|>`。Qwen3-TTS 填写服务实际提供的模型、音色和语言。
4. 核对会话 JSON 的三个路径。Windows 路径可以用正斜杠，例如 `E:/NAI/config/avatar.json`。用反斜杠时，在 JSON 中每个反斜杠要写两次。路径须指向当前机器上的实际文件。
5. 在「视频模型 → 高级：导入已有音画配置」选择 **live-session.json**，然后点击「重新检查依赖」。程序应用已保存的默认 TTS 和 LLM 设置时，工作台配置优先于会话文件里相应的引用。

示例路径、肖像哈希和模型名需要根据本机环境填写。授权确认后，将 `portrait_authorized` 改为 `true`，用以下 PowerShell 命令读取图片的 SHA-256，并替换示例中的零值。

```powershell
(Get-FileHash -Algorithm SHA256 -LiteralPath 'E:/NAI/assets/portrait.jpg').Hash.ToLowerInvariant()
```

| 会话字段 | 含义 |
| --- | --- |
| `avatar_config` | FlashHead 配置 JSON 的绝对路径，包括模型、肖像和工作进程所需目录。 |
| `tts_config` | 一种语音服务的配置 JSON 的绝对路径。 |
| `worker` | 项目提供的 `flashhead_stream_worker.py` 的绝对路径。 |
| `prefill_samples` | 开始播放前缓冲的 24 kHz 音频样本数。48000 对应 2 秒。 |
| `tts_warmup_text` | 静音准备时使用的短句。 |
| `prepared_cache` | 已备内容的单条、总容量、预取容量、条数和保留时间。可沿用示例值或自动生成的值。 |
| `llm`、`obs` | 可选。基础本机音画可以省略。LLM 密钥通过工作台和系统凭据配置。 |

完整字段约束见 NAI 仓库中的 `schemas/config/live-session.schema.json`。
