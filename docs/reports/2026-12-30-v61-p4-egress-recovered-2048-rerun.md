# 2026-12-30 V6.1 P4 出口恢复后的 2048 真机复跑与 CI 观测（仍未闭环）

承接 [2026-12-29 P4 输出上限报告](2026-12-29-v61-p4-output-limit-2048.md) §4 恢复条件。2026-12-29 23:55 后本机外部出口恢复，按优先级完成待推提交推送、`002fd21` CI 失败归因、2048 上限真机复跑与下一路径评估。**结论：`generate-paragraph` 在 `max_tokens=2048` 下仍 `RESPONSE_TRUNCATED`，2.3/2.4 未闭环，34 ACC 与实施包勾选均不变。**

## 1. 出口恢复与推送

| 项 | 观测 |
| --- | --- |
| `git ls-remote origin HEAD` | 成功返回 `002fd21f22b439d0292e5a8e9161083cb1c91675` |
| `git push origin main` | `002fd21..549ed2f  main -> main`，本地 3 个待推提交全部落库 |
| `curl https://apihub.agnes-ai.com/v1/models` | `status=200`（带代理 `tls=2.897 s`；绕代理 `tls=2.084 s`） |
| `GET /v1/models` 无凭据响应 | `success=true`，11 个模型含 `agnes-2.5-flash`、`agnes-3.0-flash`、`agnes-2.5-pro`、`agnes-3.0-pro`，仅声明 `supported_endpoint_types=["openai"]`，未公开上下文/输出上限元数据 |
| `curl https://api.github.com` | 仍偶发 `CRYPT_E_REVOCATION_OFFLINE`，但不影响 SSH git 与 GitHub API 页面读取 |

## 2. CI 失败归因与修复验证

| run | head | 结果 |
| --- | --- | --- |
| `52550908271` | `002fd21` | 双平台 step 12 `Workbench engineering scope`（`cargo xtask check --profile workbench`）失败 |
| `52559253069` | `549ed2f` | 双平台全 `success`（24 步），确认回归修复生效 |

`xtask/src/lib.rs::workbench_checks` 第 107–126 行逐包执行 `cargo test -p nai-llm-openai --locked -- --test-threads 1`。`002fd21` 把故事上限从 1024 提到 2048，却未同步 `live_generation_budget_is_bounded_and_legacy_budget_remains_fixed` 中 `1025` 应被拒的断言，因此双平台在 step 12 命中该回归。`549ed2f` 已将断言改为 `[0, 2049]` 并补 loopback 边界覆盖；这解释了此前「CI Windows step 14 不覆盖适配器单测」的误判——真正的覆盖点是 step 12 的 workbench profile。

## 3. 2048 上限真机复跑（`v61-p4-story-real-2048-recovered`）

命令：`NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-p4-story-real.mjs --out target-windows/tmp/v61-p4-story-real-2048-recovered`

结果：**45 passed / 1 failed**（约 36 s），失败于 `second propose-prompt real outline`，`blocked = {stage: "generate-paragraph", code: "STORY_QUOTA_EXHAUSTED", ms: 9532, model: "agnes-2.5-flash"}`。

`run-l1-story.stderr.log` 四行 `STORY_LLM` trace 为本次判定核心证据：

```
STORY_LLM max_tokens=2048 error= in_tokens=380 out_tokens=360 usage_known=true text_len=281   # start-topic 真实大纲成功
STORY_LLM max_tokens=2048 error=RESPONSE_TRUNCATED in_tokens=451 out_tokens=2048 usage_known=true text_len=0  # generate-paragraph 仍顶满上限
STORY_LLM max_tokens=2048 error= in_tokens=383 out_tokens=331 usage_known=true text_len=312   # propose-prompt A 真实大纲成功
STORY_LLM max_tokens=2048 error=WORKBENCH_ERROR_OUTCOME_UNKNOWN in_tokens=0 out_tokens=0 usage_known=false text_len=0  # propose-prompt B 偶发失败
```

判定：
- 出口异常已解除：`start-topic` 与 `propose-prompt A` 均拿到真实大纲与可见文本（281 / 312 字符），不再是此前的 `in_tokens=0`。
- **2048 仍不足**：`generate-paragraph` 消耗 `out_tokens=2048` 而 `text_len=0`，`finish_reason=length` 映射 `RESPONSE_TRUNCATED` → `STORY_QUOTA_EXHAUSTED`。`docs/provider-live.md` §「推理模型与 token 上限」已预判该情形：推理模型的 `reasoning_content` 会先耗尽预算，不能以上限数值本身宣称闭环。
- `propose-prompt B` 单次 `WORKBENCH_ERROR_OUTCOME_UNKNOWN`（`in_tokens=0`）导致脚本在第 46 项提前终止，后续约 57 项未执行；鉴于出口刚恢复且 `api.github.com` 仍有吊销检查抖动，按瞬断处理，不作上游服务不可用结论。
- 按既有边界，**不勾选 2.3/2.4、不改 `tests/v561/registry.yaml`（保持 `2 passed / 1 blocked / 31 pending`）、不归档 `add-storytelling-skill`**。

## 4. 路径 ③ 评估（待用户拍板）

| 路径 | 改动面 | 评估 |
| --- | --- | --- |
| A. 继续提高上限（如 4096） | `adapters/llm-openai`、`semantic.rs`、`live-session.schema.json`、契约与单测、报告；不改请求体契约 | 属已批准「放宽上限」路径延续、风险低；但大纲仅用 331–360 tokens 即产出可见正文，段落思考链超过 2048 且长度未知，4096 仍可能空心，需真机再验 |
| B. 关闭推理模型思考模式参数 | 请求体新增 `chat_template_kwargs` / `enable_thinking` 等字段并同步契约与跨语言断言 | 对症（把预算留给可见正文），但**改请求体契约，按报告 §4 需另行授权**；且需确认上游 `agnes-2.5-flash` 具体字段形状 |
| C. 改配非推理模型 | 真机模型配置与目录，可能涉及凭据库重封 | 需操作员在场/授权；可避开思考链，但与当前推理模型验收目标不同 |

推荐：先做 A（4096）做一次有界真机验证；若仍 `RESPONSE_TRUNCATED`，再就 B 请求契约变更授权。该选择待用户确认，本轮未擅自实施 A/B/C 中任何一项。

## 5. 4096 上限有界验证（用户批准路径 A，仍未闭环）

按用户确认实施路径 A：`adapters/llm-openai` `OutputLimit::AtMost(4096)`、`semantic.rs` 校验 `256..=4096` 与故事默认 4096、`live-session.schema.json`、`tests/v561/live-session-contract.test.cjs`、`scripts/check-v561-p4-story-real.mjs` 的 `max_tokens=4096` trace 断言与 `docs/provider-live.md` 同步；`base_url` 长度上限 2048 不变。离线验证：`nai-llm-openai` 单测通过（含 `(512/4096) × (stop/length)` loopback 边界）、契约+平台 306/306、V5.6.1 76/76（本地门控在 `nai-foundation-sqlite` 的 `rejects_symlink_escape_when_parent_exists` 命中已知 `Os 1314` 特权限制，该单测在 CI 正常执行）、域库 107/107、前端构建与命令/架构守卫通过、34 ACC 未改、凭据扫描 4014 文件 0 命中、OpenSpec 207/207。

重编桌面 exe 后真机复跑（`v61-p4-story-real-4096-recovered`）：**`[p4] ok 103 checks; paragraph stage blocked: STORY_QUOTA_EXHAUSTED`**，`blocked={stage:"generate-paragraph", code:"STORY_QUOTA_EXHAUSTED", ms:11446, model:"agnes-2.5-flash"}`。四次真实 `STORY_LLM` trace：

```
STORY_LLM max_tokens=4096 error= in_tokens=380 out_tokens=395 usage_known=true text_len=407
STORY_LLM max_tokens=4096 error=RESPONSE_TRUNCATED in_tokens=450 out_tokens=4096 usage_known=true text_len=0
STORY_LLM max_tokens=4096 error= in_tokens=383 out_tokens=392 usage_known=true text_len=362
STORY_LLM max_tokens=4096 error= in_tokens=377 out_tokens=597 usage_known=true text_len=293
```

判定：
- 出口稳定：103/103 项检查通过，包括此前偶发失败的 `propose-prompt B`（597 tokens / 293 字符可见文本）。
- **单纯加高上限已无边际收益**：`generate-paragraph` 的 `in_tokens=450` 与 2048 时 `451` 几乎相同，却把 `out_tokens` 从 2048 顶到 4096 仍 `text_len=0`，耗时从 9532 ms 增至 11446 ms。推理模型的思考链超过 4096，继续加高上限只会线性放大延迟与成本，不能宣称 2.3/2.4 闭环。
- 下一步须转向路径 B（关闭思考模式参数，需授权改请求体契约并确认上游字段形状）或路径 C（改配非推理模型，需操作员授权）。本轮保持 2.3/2.4 未勾、34 ACC `2 passed / 1 blocked / 31 pending`、`add-storytelling-skill` 活动。
