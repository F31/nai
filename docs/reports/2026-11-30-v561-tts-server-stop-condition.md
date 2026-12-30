# 2026-11-30 CosyVoice 早停根因排查：客户端之外的两条路都暂不采用

## 范围与结论

本轮只做实验轨（ADR 0203）：不移动任何 34ACC，不改 Rust 源码，**不动客户端已落地的地板判定与
五次重试**。排查对象是本机 `cosyvoice3-api`（WSL Ubuntu24.04LTS，端口 50000）为何对同一句
「这是第一句。」有时只输出 0.12–0.4 秒。

结论有两条：

1. 提高 `min_token_text_ratio`（2→6）不是杠杆。实测没有减少塌陷，反而引入撞 `max_len` 的
   4.8 秒输出；该参数已恢复原值。
2. 根因有直接证据：6 个文本 token 的请求，早停时 LLM 只产出 3–4 个 speech token 就收到 EOS，
   而 `min_len` 按公式应为 12。`min_tokens` 在这个部署里没有阻止早停，`max_tokens` 则确实生效
   （有请求恰好停在 120）。服务端内部修复需要改 `llm.py`，不在现有挂载层内，本轮不越界。

## 服务端改动面

容器通过 bind mount 使用 `/root/CosyVoice/docker/patches/` 下的补丁，而不是改镜像内上游源码。
已挂载的补丁包括 `model.py`、`server.py`、`nai_request_gate.py`、`nai_first_pcm.py`、
`nai_condition_cache.py`、`cosyvoice_completion_service.py`。`cosyvoice/llm/llm.py` **不在**挂载
列表中，其默认 `min_token_text_ratio=2` / `max_token_text_ratio=20` 由调用方沿用。

`llm.py:497-498` 计算 `min_len = int(text_len * min_token_text_ratio)`；`model.py` 的 `llm_job`
调用 `self.llm.inference(...)` 时不传 ratio，因此走默认。

## 实验 A：ratio 2→6（已回退）

在 `model.py` 的 `llm_job` 调用处加 `min_token_text_ratio=6`，重启容器，用
`v561_avatar_input_probe` 对同一句「这是第一句。」连跑 10 次：

| # | 结果 | 样本 | 首包/总耗时 |
|---|---|---|---|
|1|成功|115 200|1897 / 9654 ms|
|2|成功|115 200|1933 / 4747 ms|
|3|成功|115 200|1819 / 4555 ms|
|4|成功|34 560|1200 / 1256 ms|
|5|成功|20 160|861 / 1539 ms|
|6|成功|35 520|1217 / 1275 ms|
|7|Truncated|—|—|
|8|成功|33 600|1082 / 2318 ms|
|9|Truncated|—|—|
|10|Truncated|—|—|

115 200 样本 = 4.8 秒，正好是 `6×20=120` 个 speech token 的 `max_len` 上限对应的音频长度；正常
可用片段本来是 0.88–2.16 秒。也就是说这次改动只让一部分请求从「提前 EOS」变成「拖到上限」，
塌陷仍是 3/10。

**实验设计缺陷必须记下**：ratio=6 与随后恢复 ratio=2 的两次测量都重启了容器，而重启本身改变了
服务端行为（见下），两次结果几乎逐次相同，因此这组 A/B **不能**用来归因 ratio。能确定的只有
「ratio=6 没有消除塌陷，且带来 4.8 秒输出」，足以否决采用它。

## 实验 B：重启后的 ratio=2 与诊断日志

把补丁恢复为原值（sha256 `35603baa…`），只加 stderr 诊断行，重启后同样跑 10 次：

| # | 结果 | 样本 |
|---|---|---|
|1|成功|115 200|
|2|成功|115 200|
|3|成功|115 200|
|4|成功|34 560|
|5|成功|20 160|
|6|成功|35 520|
|7|Truncated|—|
|8|成功|33 600|
|9|Truncated|—|
|10|Truncated|—|

与 ratio=6 **逐次相同**。这坐实了 ratio 不是杠杆，也暴露一个此前的观察盲点：11-29 的 10 次
实测没有 4.8 秒输出，重启后的服务却稳定出现。重启前后行为有漂移，但本轮没有继续追这个漂移，
因为它不影响下面更直接的结论。

诊断行打在 `model.py` 的 `llm_job` 消费循环出口，记录每次请求的原始 token 数、保留数、被静音
裁剪跳过数和文本 token 数。30 条记录（摘录）：

```
NAI_LLM_JOB raw=3 kept=3 skipped=0 text_tokens=6
NAI_LLM_JOB raw=4 kept=4 skipped=0 text_tokens=6
NAI_LLM_JOB raw=120 kept=120 skipped=0 text_tokens=6
NAI_LLM_JOB raw=21 kept=21 skipped=0 text_tokens=6
NAI_LLM_JOB raw=39 kept=36 skipped=3 text_tokens=6
```

- `text_tokens=6` ⇒ `min_len=12`、`max_len=120`。
- 早停请求的 `raw=3/4`，远低于 `min_len`。`min_tokens=12` 没有拦住 EOS。
- 4.8 秒请求恰好 `raw=120`，说明 `max_tokens` 生效。
- `skipped` 多为 0，只有一条为 3 ⇒ 连续静音裁剪不是早停主因。

因此早停发生在 LLM 生成层，不在 flow/hift 或静音裁剪，也不在 Rust 客户端。客户端能观测到的
只有音频长度，所以上一轮落地的「长度地板 + 有界重试」仍是唯一可用的客户端防线。

## 当前状态

服务端补丁已恢复实验前字节：`/root/CosyVoice/docker/patches/model.py` 的 sha256 为
`35603baaf324825702e7f2f157f9da42897c68f1421d28a89a9b3676945e7e72`，容器内已重启并确认
`/health` 返回 `status=ok, busy=false`。诊断行、ratio 参数、额外 import 全部移除。
Rust 工作区无源码改动；本轮提交仅此报告。

## 下一步选项（需要选择，不自行越界）

- **A. 服务端修早停**：新增 `llm.py` 的 bind mount，在 `inference_wrapper` 的 vLLM 路径里手动
  拦住早到的 EOS 直到 `min_len`（或在非 vLLM 路径核对 `sampling_ids` 的 `ignore_eos`）。收益是
  一次合成即可交付；代价是改动上游文件、扩大补丁面，且需要重跑本轮的 10 次实测与听感检查。
  超出当前挂载层，须显式授权。
- **B. 维持现状**：接受有界重试后约 7/10 的成功率，剩余句子以 `WORKBENCH_ERROR_TRUNCATED`
  明确失败，不静音播放。改动为零。
- **C. 服务端早拒绝**：在已挂载的 `model.py` 里对 `raw < min_len` 的结果直接失败，省掉无效
  PCM 生成与回执查询；**不改变成功率**，客户端重试次数与口径都不变。收益有限。

34ACC 与 V5.6.1 基线均不受本轮影响。所有数字来自本机实测，未调用云付费服务。
