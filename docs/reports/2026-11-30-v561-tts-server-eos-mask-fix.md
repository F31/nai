# 2026-11-30 服务端早停修复：EOS 掩码口径与它的代价

## 结论

上一份报告定位到「6 个文本 token 的请求，早停时 LLM 只产出 3–4 个 speech token 就收到 EOS，
而 `min_len=12` 没拦住」。本轮找到了具体原因并落地修复：**EOS 掩码的口径错了**。同一句
「这是第一句。」的 10 次实测从 7/10 成功（其余 `Truncated`）变成 **10/10 单次合成成功**，
客户端 `model_calls` 全部为 1。代价是撞 `max_len` 的 4.1–4.8 秒输出从 3/10 增至 6/10；
这不是无代价的净收益，是否保留见文末。

## 根因：只屏蔽了三个停止 token 中的一个

`cosyvoice/llm/llm.py` 中：

- `Qwen2LM.sampling_ids`（157–159 行）在 `ignore_eos=True` 时只执行
  `weighted_scores[self.speech_token_size] = -inf`；
- `CosyVoice3LM`（682 行）的 `eos_token = speech_token_size + 1`；
- `CosyVoice3LM.stop_token_ids`（703 行）是 `[speech_token_size + i for i in range(200)]`；
- 非 vLLM 路径 `inference_wrapper`（543 行）在 `i < min_len` 时调用
  `sampling_ids(..., ignore_eos=True)`，随后用 `if top_ids in self.stop_token_ids: break` 收尾。

于是 `ignore_eos` 屏蔽的是 `size`，真正让循环停下的 `size+1`（以及 `size+2`）仍然可以被采样。
`min_tokens/min_len` 的语义本身没错，是掩码集合少覆盖了两个 ID。容器没有 vLLM 参数，走的就是
这条非 vLLM 路径，所以上一轮看到的 `raw=3/4` 与 `min_len=12` 并不矛盾。

## 尝试一：新增 `llm.py` 挂载（失败，已回滚）

原计划是把修好的 `llm.py` 作为新的 bind mount 挂进容器。从 `docker inspect` 逐项复现了全部
挂载、环境变量、GPU 请求和 CMD，只多一条 `llm.py` 挂载，起临时容器 `cosyvoice3-api-patched`。
结果是启动即失败并因 `unless-stopped` 反复重启：

```
File "/workspace/CosyVoice/runtime/python/fastapi/server.py", line 136, in <module>
    from nai_first_pcm import install as _nai_install
ModuleNotFoundError: No module named 'nai_first_pcm'
```

镜像 `cosyvoice3:latest` 的 `fastapi/` 目录里只有 `client.py` 和 `server.py`；原容器能跑依赖的是
运行中额外加入的模块，而它**不在 inspect 的挂载列表里**，重建容器无法复现这一隐含状态。
已停止并删除临时容器，重新启动原容器恢复服务（`/health` 回到 `status=ok, busy=false`）。
这条路的教训是：重建容器前必须确认镜像内文件与运行态文件一致，不能只照抄 inspect。

## 落地：在既有挂载层修掩码

不重建容器，改已经在 bind mount 里的 `model.py`。在 `llm_job` 入口给 `self.llm` 实例一次性安装
采样函数包装：仅在 `ignore_eos=True` 时把**整个** `stop_token_ids` 集合置为 `-inf`，再交给原采样器
（传 `ignore_eos=False` 避免重复掩码）；`ignore_eos=False` 或模型没有 `stop_token_ids` 时原样转发，
不影响其他调用方。安装标记 `_nai_full_stop_eos_mask` 保证每个模型实例只装一次。

补丁文件 `/root/CosyVoice/docker/patches/model.py`，sha256
`15c0b81f1bd5c52e8255f7ec62d30439ccb6fd3bb096523552088020aa371b13`；容器内读回同一哈希，
重启后 `/health` 为 `ok / busy=false`。本地留档 `target-windows/cosy-model.py`，回滚基线
`target-windows/cosy-model.py.bak`（sha256 `35603baa…`）。Rust 源码零改动。

## A/B：同句十次

两次测量都用 `v561_avatar_input_probe`，配置 `default-tts.json`，49 帧预算，同一句文本。
基线取自上一份报告的 ratio=2 行；修复后新增 `target-windows/fix-1.out` … `fix-10.out`。

| # | 基线结果 / 样本 | 修复后结果 / 样本 | 修复后 `model_calls` |
|---|---|---|---|
|1|成功 / 115 200|成功 / 25 920|1|
|2|成功 / 115 200|成功 / 31 680|1|
|3|成功 / 115 200|成功 / 97 920|1|
|4|成功 / 34 560|成功 / 97 920|1|
|5|成功 / 20 160|成功 / 46 080|1|
|6|成功 / 35 520|成功 / 98 880|1|
|7|Truncated|成功 / 35 520|1|
|8|成功 / 33 600|成功 / 104 640|1|
|9|Truncated|成功 / 107 520|1|
|10|Truncated|成功 / 115 200|1|

- 成功率 7/10 → **10/10**，且不需要客户端重试（`model_calls=1`）。
- 修复后最小样本 25 920（1.08 秒），全部高于该句的长度地板，没有静音播放风险。
- **代价**：4.1–4.8 秒的长输出从 3/10 增至 6/10（97 920–115 200 样本）。EOS 被强行拦住之后，
  模型在剩余步数里不再产出停止 token，一路生成到 `max_len=120`。正常片段是 1.08–1.92 秒，
  六字句读 4.8 秒显然不自然。上一轮 ratio=6 的失败正是同一种表现，这次只是把它换成了更高的
  交付率。

## 回滚

```bash
cp /mnt/e/projects/nai/target-windows/cosy-model.py.bak \
   /root/CosyVoice/docker/patches/model.py
docker restart cosyvoice3-api
```

判据：容器内 `sha256sum /workspace/CosyVoice/cosyvoice/cli/model.py` 回到
`35603baaf324825702e7f2f157f9da42897c68f1421d28a89a9b3676945e7e72`，`/health` 回到
`status=ok, busy=false`。客户端的地板判定与五次重试完全不受回滚影响。

## 判断与下一步

如果优先「句子必须说完、不能静音播放」，保留本修复；如果优先「语速自然」，6/10 的长输出不可接受，
应当回滚并回到上一份报告的 B 方案。要同时拿到两者，需要让模型在被拦住 EOS 之后仍能正常收尾，
这已经不是改一个掩码集合能解决的，需要服务端生成策略层面的实验（例如只在 EOS 出现时续写到
地板、而不是全程屏蔽停止 token），属于新一轮实验而非本轮改动。

本轮所有数字来自本机实测；未调用云付费服务；未改动 34ACC、V5.6.1 基线或任何 Rust 源码。
