# 2026-12-30 V6.1 P4 路径 C：隔离模型替换真机验证（未闭环）

承接 [路径 B 报告](2026-12-30-v61-p4-path-b-disable-thinking.md) 与用户选择的「换长度遵循更强的模型」。在**不修改用户默认模型库、不绕过凭据体系**的前提下，用既有 `vault::open_model_key` / `vault::seal_model_key` 把同一 API key 按新模型 AAD `[endpoint, model]` 重封到隔离种子库，对 `agnes-3.0-flash` 与 `agnes-3.0-pro` 做有界真机验证。**结论：两模型均不能在不放宽验收判据下闭环 2.3/2.4；34 ACC 保持 `2 passed / 1 blocked / 31 pending`。**

## 1. 隔离切换方法

- 源：`%LOCALAPPDATA%\nai-v561\nai.db` 的 `workbench.text_models`（`active=agnes-2.5-flash`、`base_url=https://apihub.agnes-ai.com/v1`）。
- 通过 `adapters/llm-openai/src/vault.rs::open_model_key` 解出明文密钥（仅内存），以 `seal_model_key(endpoint, new_model, key)` 生成新 AAD 密文；Windows Credential Manager 仅按标准流程新增对应 DEK 条目，明文未落盘、未打印。
- 复制默认库到 `target-windows/tmp/model-db-agnes3/nai.db` 作为 `--model-db` 隔离种子库，仅替换其中 `active` 与新模型 `credential_cipher`；用户默认 `nai.db` 未改动。临时重封示例与中间 JSON 已删除，未进入仓库。

## 2. 真机对照

| 模型 | 结果 | `STORY_LLM` / `STORY_PARAGRAPH` trace | 判定 |
| --- | --- | --- | --- |
| `agnes-2.5-flash`（路径 B 基线） | 16/17，`STORY_SENTENCE_OUT_OF_RANGE` | `out_tokens≈110–126 text_len≈485–533`；`sentences=5 char_lens≈[30..36]` | 截断解除，每句 30–36 字 < 48 字下限（3 秒 × 16 字/秒） |
| `agnes-3.0-flash` | 16/17，`STORY_PARAGRAPH_OUT_OF_RANGE` | `out_tokens=184 text_len=752`；`sentences=5 char_lens=[50,48,44,49,48]` | 5 句全部达 ≥3 秒下限，但总 239 字 ≈ 15 秒 < 20 秒段长下限 |
| `agnes-3.0-flash`（结构化字数要求后） | 16/17，`STORY_PARAGRAPH_OUT_OF_RANGE` | `out_tokens=152 text_len=612`；`sentences=5 char_lens=[36,36,40,36,35]` | 183 字，字数进一步下降，提示词强化不稳定 |
| `agnes-3.0-pro` | 13/17，`STORY_GENERATION_FAILED` | `HTTP_403 in_tokens=0 out_tokens=0` | 当前 API key 无该模型访问权限，不可用 |

`apps/workbench-desktop/src/bin/commands/runtime.rs` 本轮追加把字数约束同时放进结构化 `input.requirements`（句数、每句汉字上下限、总字下限），并强化提示词「下限不可少于，必须写满」；未放宽任何 `sentence_min_secs`/`paragraph_min_secs`/`chars_per_second` 判据，宿主单测 72/72 通过。

## 3. 边界与下一步

三个可用模型在关闭思考模式下均已消除 `RESPONSE_TRUNCATED`，但无法稳定产出满足真机口播时长基线（3–8 秒/句、20–40 秒/段、16 字/秒）的 320–360 汉字 5 句段落：`agnes-2.5-flash` 句太短、`agnes-3.0-flash` 句长达标而段太短且波动、`agnes-3.0-pro` 403。继续盲目调提示词或加高上限不具收敛性。

需用户决策：
1. **授权调整真机口播时长口径**（属 34 ACC 基线变更，须同步判据与报告），例如按实际模型输出把段长下限从 20 秒或每句下限从 3 秒调整到可稳定达到的区间；
2. **转 ④ 推进其余 31 项 ACC 真机点验**，把 2.3/2.4 记为受模型长度遵循能力阻塞；
3. 若账号开通 `agnes-3.0-pro` 等 pro 模型权限，再按其实际输出复核。
