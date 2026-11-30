# CosyVoice3 容器重建配方：补齐两个未挂载的运行态模块

## 结论

上一轮发现按 `docker inspect` 复现容器会启动失败（`ModuleNotFoundError: nai_first_pcm`）。根因不是镜像缺文件，而是**运行态容器里有两个模块不在挂载列表、也不在镜像内**：`nai_first_pcm.py` 与 `nai_condition_cache.py`。本轮把它们加入挂载清单，在 50001 临时端口完整重建并通过 health 与一次真实合成；生产 50000 容器未被改动，临时容器已删除。

这把「服务端 EOS 掩码补丁只活在当前容器里」的风险从不可复现降为**有配方、有哈希、有验证证据**。补丁本身仍是运行态 bind mount，不随 git 发布。

## 证据链

1. `docker inspect cosyvoice3-api` 的挂载只有 6 条：
   `model.py`、`file_utils.py`、`cosyvoice_completion_service.py`、`nai_request_gate.py`、`server.py`、`pretrained_models`。
2. 镜像 `cosyvoice3:latest`（image id `sha256:7b20a3b6da8e0aeff0d9a7548379e8106038efa8fd3622a9b46f3e766c7f5cb2`）的 `runtime/python/fastapi/` 只有 `client.py`、`server.py`。
3. 运行容器同一目录实际有 7 个文件，多出 `nai_first_pcm.py`、`nai_condition_cache.py`；`server.py:136-139` 在模型装载时显式 `from nai_first_pcm import install` 和 `from nai_condition_cache import install`。
4. WSL 宿主 `/root/CosyVoice/docker/patches/` 里两个模块的哈希与容器内完全一致，所以它们不需要重新发明，只需要挂进去。

| 文件 | sha256 |
|---|---|
| `model.py`（含 EOS 掩码补丁） | `15c0b81f1bd5c52e8255f7ec62d30439ccb6fd3bb096523552088020aa371b13` |
| `file_utils.py` | `dfe3b2ce4f73915d39bbca330ae578b98f74c9f6ca9cb865e829f2232c35cc51` |
| `cosyvoice_completion_service.py` | `4ac5880b80caa7f706037363807f2da504c9e98a41309a3a6d193b3e196c3ca2` |
| `nai_request_gate.py` | `6246291c030343f891b68ab42445b672a3cda18c66add738afb772d98d334a39` |
| `nai_first_pcm.py` | `aaaca1a9d8bb511146994a6c2aecb424995c6c7698c1c51afa50225dacd2dbe8` |
| `nai_condition_cache.py` | `6efa42d08e6a68628f597939cdb0a8185f9e68ae0abb9094abb2f132b4d4f04c` |
| `server.py` | `bb504c315564b094448cde33bf755a2f1605bc7f89dcdf665b36cda3c0fe0b41` |

## 重建命令

在 WSL（Ubuntu24.04LTS）以 root 执行。端口 50001 仅用于验证；正式恢复时改回 50000 并确认生产容器已停止。

```bash
docker run -d --name cosyvoice3-api-rebuild-check --gpus all -p 50001:50000 \
  -e http_proxy=http://127.0.0.1:7890 \
  -e HTTPS_PROXY=http://127.0.0.1:7890 \
  -e https_proxy=http://127.0.0.1:7890 \
  -e HTTP_PROXY=http://127.0.0.1:7890 \
  -e NO_PROXY=localhost,127.0.0.1 \
  -e no_proxy=localhost,127.0.0.1 \
  -e LANG=C.UTF-8 -e LC_ALL=C.UTF-8 \
  -e DEBIAN_FRONTEND=noninteractive -e PYTHONUNBUFFERED=1 \
  -e PYTHONPATH=/workspace/CosyVoice:/workspace/CosyVoice/third_party/Matcha-TTS \
  -v /root/CosyVoice/docker/patches/model.py:/workspace/CosyVoice/cosyvoice/cli/model.py:ro \
  -v /root/CosyVoice/docker/patches/file_utils.py:/workspace/CosyVoice/cosyvoice/utils/file_utils.py:ro \
  -v /root/CosyVoice/docker/patches/cosyvoice_completion_service.py:/workspace/CosyVoice/runtime/python/fastapi/cosyvoice_completion_service.py:ro \
  -v /root/CosyVoice/docker/patches/nai_request_gate.py:/workspace/CosyVoice/runtime/python/fastapi/nai_request_gate.py:ro \
  -v /root/CosyVoice/docker/patches/nai_first_pcm.py:/workspace/CosyVoice/runtime/python/fastapi/nai_first_pcm.py:ro \
  -v /root/CosyVoice/docker/patches/nai_condition_cache.py:/workspace/CosyVoice/runtime/python/fastapi/nai_condition_cache.py:ro \
  -v /root/CosyVoice/runtime/python/fastapi/server.py:/workspace/CosyVoice/runtime/python/fastapi/server.py:ro \
  -v /root/CosyVoice/pretrained_models:/workspace/CosyVoice/pretrained_models \
  7b20a3b6da8e0aeff0d9a7548379e8106038efa8fd3622a9b46f3e766c7f5cb2 \
  python runtime/python/fastapi/server.py --port 50000 --model_dir pretrained_models/Fun-CosyVoice3-0.5B
```

代理环境变量为与当前生产容器逐项一致而保留；本机回环请求由 `NO_PROXY` 覆盖，合成不依赖外网。若选择回滚 EOS 掩码，把 `model.py` 挂载源改为回滚基线 `target-windows/cosy-model.py.bak`（sha256 `35603baaf324825702e7f2f157f9da42897c68f1421d28a89a9b3676945e7e72`），其余不变。

## 验证结果

- 临时容器启动后 `/health` 返回 `status=ok`、`busy=false`、`sample_rate=24000`、`gpu_cancellation_supported=false`。
- 容器内四个关键模块哈希与上表完全一致，包括 `model.py` 的 EOS 掩码补丁哈希 `15c0b81f…`。
- `v561_avatar_input_probe` 指向 50001，同句「这是第一句。」一次调用：`samples=25920`、`eos_verified=true`、`model_calls=1`、`first_pcm_ms=13881`、`completed_ms=13940`。首包 13.9 秒是这次冷容器首请求的实测值，不用于推断稳态延迟。
- 生产容器 `cosyvoice3-api` 在同期间 `/health` 始终 `ok/idle`；验证结束后 `docker rm -f cosyvoice3-api-rebuild-check`，当前只剩生产容器。

## 边界

本轮只验证「镜像 + 完整挂载 + 启动参数」能复现可服务状态；未做 10 次同句成功率统计、人工听感、长稳或 GPU 取消验证。EOS 掩码的 10/10 与 6/10 长输出权衡仍按 `docs/reports/2026-11-30-v561-tts-server-eos-mask-fix.md` 保留，等待真人听感决策。Rust 源码、34 ACC 与 V5.6.1 基线均未改动；未调用云付费服务。
