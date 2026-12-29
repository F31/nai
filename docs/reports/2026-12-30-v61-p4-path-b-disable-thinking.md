# 2026-12-30 V6.1 P4 路径 B：关闭思考模式参数（解除截断，暴露句长遵循不足）

承接 [4096 上限与出口恢复报告](2026-12-30-v61-p4-egress-recovered-2048-rerun.md) §4 与用户授权的路径 B。已按 Agnes 官方 OpenAI 兼容契约把故事段落调用的思考模式关闭并同步跨语言绑定。**结论：`RESPONSE_TRUNCATED` 已解除，但模型在关闭思考后输出句长低于真机验收基线（3–8 秒/句、16 字/秒），2.3/2.4 仍未闭环；未放宽任何验收判据，34 ACC 保持 `2 passed / 1 blocked / 31 pending`。**

## 1. 官方字段依据

[Agnes 2.5 Flash 文档](https://wiki.agnes-ai.com/zh-Hans/docs/agnes-25-flash) 明确：OpenAI 兼容请求以 `chat_template_kwargs: {"enable_thinking": true}` 启用 Thinking，单次输出上限 65.5K tokens。故关闭思考的对称形状为 `chat_template_kwargs: {"enable_thinking": false}`。

## 2. 契约与代码改动

| 位置 | 变更 |
| --- | --- |
| `schemas/workbench/foundation.proto` | `LlmWorkerRequest` 新增 `bool disable_thinking=10`（prost 默认 false，不改变既有调用方） |
| 生成绑定 | `cargo xtask schema` 同步 `crates/nai-contracts/src/generated/nai.workbench.v1.rs`、`packages/contracts-ts/src/generated/workbench/foundation.ts`、`native/contracts/generated/workbench/foundation.pb.{cc,h}`；`schema --check` 无漂移 |
| `adapters/llm-openai/src/lib.rs` | `disable_thinking && !connection_test` 时注入 `chat_template_kwargs: {"enable_thinking": false}`；新增 `disable_thinking_sends_openai_compatible_chat_template_kwargs` loopback 单测覆盖 `(true,false)/(false,false)/(true,true)` 三态 |
| `apps/workbench-desktop/src/bin/faq/semantic.rs` | 仅故事段落 `generate_paragraph` 设 `disable_thinking: true`；FAQ、实时问答、连接测试与历史引擎调用保持 false |
| `apps/workbench-desktop/src/bin/commands/runtime.rs` | 段落提示词保留 `{count} 句` 与字数区间，强化「数组恰好 5 个字符串元素、每元素只含一句、不得合并」；新增 `normalize_story_sentences` 按句末标点确定性切句（仅格式归一化，仍由 `StorySkill::validate_candidates` 严格校验句长/段时间），附纯函数单测；`NAI_TRACE_STORY` 下打印 `STORY_PARAGRAPH sentences=… char_lens=…`（不落正文） |
| `schemas/studio/semantic-model.schema.json`、`docs/provider-live.md` | 上限补齐 4096，记录思考模式开关与字段形状 |

## 3. 真机复跑证据

| 运行 | 结果 | `STORY_LLM` trace |
| --- | --- | --- |
| `v61-p4-story-real-no-thinking` | 16/17，`STORY_SENTENCE_OUT_OF_RANGE` | `out_tokens=110 text_len=485`（**不再截断**，约 3.3 s） |
| `v61-p4-story-real-no-thinking-diag` | 16/17，`STORY_SENTENCE_OUT_OF_RANGE` | `sentences=1 char_lens=[166]`：模型把整段塞进 1 个数组元素 |
| `v61-p4-story-real-no-thinking-v2` | 16/17，`STORY_SENTENCE_OUT_OF_RANGE` | `sentences=5 char_lens=[30,31,29,31,30]`：切句归一化生效，但每句仅 29–31 字 |
| `v61-p4-story-real-no-thinking-v3` | 16/17，`STORY_SENTENCE_OUT_OF_RANGE` | `sentences=5 char_lens=[36,35,33,32,30]`：稳定 5 句但偏短 |

真机验收基线为 `sentence_min_secs=3`、`sentence_max_secs=8`、`chars_per_second=16`（即每句 48–128 个有效发音字，段落 20–40 秒），提示词要求 5 句 × 64–72 汉字 = 320–360 汉字。`agnes-2.5-flash` 关闭思考后稳定输出 5 句 × 30–36 字（约 166 汉字），因此所有句子均低于 3 秒下限，被 `validate_candidates` 正确判为 `STORY_SENTENCE_OUT_OF_RANGE`。这是模型在短回复风格下的长度遵循能力问题，**不是截断、也不是解析缺陷**。

## 4. 验证读数

| 检查 | 结果 |
| --- | --- |
| `cargo xtask schema --check` | 无漂移（35 capabilities / 327 protobuf messages） |
| 宿主单测 `--bin nai-workbench` | 72 passed / 0 failed / 6 ignored（含提示词与切句归一化单测） |
| `cargo test -p nai-llm-openai --locked` | lib 30 + 集成 5/2/10，全部通过 |
| 契约+平台 / V5.6.1 | 306/306；97/97，0 skip |
| 架构守卫 / OpenSpec / 凭据扫描 | 38 条命令、670 保留项；207/207；4014 文件 0 命中 |
| `node scripts/check-v561-registry.mjs` | 34 ACC，`2 passed / 1 blocked / 31 pending`（未改） |

本地完整 `xtask check --profile workbench` 仍受两处已记录的本地工具链限制影响（symlink 特权 `Os 1314`、`nai-foundation-sqlite` 单测；以及 rustup shim 下的 `CosyVoice DTO rustfmt failed`，以真实 rustfmt 与缓存 protoc 3.21.12 执行 `schema --check` 已绕过），对应步骤由 CI 双平台执行。

## 5. 边界与下一步

本轮**不宣称 2.3/2.4 闭环**，不勾选 `registry.yaml` 或实施包。可选下一步（均需授权/操作员在场）：
1. **调整真机口播时长口径**（如 `sentence_min_secs` 或 `chars_per_second`）以匹配短句输出——属验收口径变更，不应在无授权下放宽；
2. **换用长度遵循更强的文本模型**（如 `agnes-3.0-flash` / `agnes-2.5-pro`），保留 `disable_thinking` 与所有判据；
3. **保持路径 B 代码与阻塞证据**，2.3/2.4 记为受模型长度遵循能力阻塞，转 ④ 推进 31 项 ACC 真机点验。
