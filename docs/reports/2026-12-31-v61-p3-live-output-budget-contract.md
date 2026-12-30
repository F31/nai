# 2026-12-31 V6.1 P3 实时回答输出预算上限与 `live-session` 契约对齐（`reply_llm` 1024→4096）

承接 [实时回答默认预算报告](2026-12-31-v61-p3-llm-budget-default.md) §5 记录的残余不一致：目录与 `schemas/config/live-session.schema.json` 允许 `max_output_tokens` 至 4096，而引擎 `apps/workbench-engine/src/speech/reply_llm.rs::Config::validate` 仅接受 `256..=1024`；操作员为故事段落把共用目录条目设为 2048/4096 时，实时回答会以 `LLM_CONFIG_INVALID` 拒绝。本轮把引擎校验对齐到已批准的 `live-session` 契约上限，默认 512 与朗读字数约束不变。未改操作员配置与 `%LOCALAPPDATA%\nai-v561\nai.db`、未改命令面/权限表/proto/前端/34 ACC 判据与状态，未重跑真机。

## 1. 缺陷：引擎校验落后于已批准的 `live-session` 契约

- **契约侧（最新决定）**：`schemas/config/live-session.schema.json` 的 `llm.max_output_tokens` 为 `minimum: 256 / maximum: 4096 / default: 512`，`tests/acceptance/live-session-contract.test.cjs` 明确断言 `4096` 合法、`4097` 与 `0` 非法。该上限随 2026-12-30 经批准的故事输出预算放宽（提交 `12e8dca`，`semantic.rs::validate` 同步为 `256..=4096`、故事默认 4096）一并进入实时会话契约；2026-11-18 的实时 `256..=1024` 口径已被这次批准的上限覆盖，但只改了桌面侧与 schema，未同步引擎。
- **传递链**：`semantic.rs::live_value()` 对显式配置值原样透传 → `setup.rs:47` 写入会话 profile 的 `llm` → 引擎 `live::control::Profile` 将该项反序列化为 `reply_llm::Config` → `live::control` 载入会话时调用 `llm.validate()`（`apps/workbench-engine/src/live/control.rs:268`）。
- **失效点**：`reply_llm::Config::validate` 的 `!(256..=1024).contains(&self.max_output_tokens)` 使 2048/4096 的会话 profile 在载入阶段整体校验失败，即使目录保存与 schema 校验均已通过；默认 512 路径未触发。

## 2. 修复

- `apps/workbench-engine/src/speech/reply_llm.rs`：新增命名常量 `DEFAULT_OUTPUT_TOKENS: u32 = 512`、`MIN_OUTPUT_TOKENS: u32 = 256`、`MAX_OUTPUT_TOKENS: u32 = 4096`；`default_output_tokens()` 与 `Config::validate()` 共同引用，校验范围改为 `256..=4096`，与 `live-session` schema 及桌面目录校验一致。
- **未改的安全边界**：默认仍 512；`max_answer_chars` 仍 `8..=128`（实时朗读长度单独约束）；`deadline_ms` 仍 `100..=15000`；输出截断仍映射 `LLM_ANSWER_TRUNCATED`，不因预算放宽而放宽验收判据。
- `docs/provider-live.md`：把实时回答段落的口径更新为「默认 512 与 schema 一致；引擎按同一契约接受 `256..=4096`，共用目录条目为故事配置的 2048/4096 不再被实时回答以 `LLM_CONFIG_INVALID` 拒绝；朗读仍由 `max_answer_chars` 约束、截断仍 `LLM_ANSWER_TRUNCATED`」。

## 3. 回归单测与注入反证

- 新增 `reply_llm::tests::output_budget_accepts_live_session_contract_ceiling`：`256 / 1024 / 2048 / 4096` 全部 `Ok(())`；`0 / 255 / 4097` 全部 `Err("LLM_CONFIG_INVALID")`。
- 既有 `generation_allowance_is_configured_separately_from_spoken_length` 同步把 `1025` 的期望由拒绝改为接受（默认 512 与 `0` 拒绝、朗读字数约束断言保留）。
- **注入反证**：把 `MAX_OUTPUT_TOKENS` 临时改回 `1024`，新单测以 `budget 2048 must match the live-session schema: left: Err("LLM_CONFIG_INVALID") / right: Ok(())` 失败（`0 passed; 1 failed`）；恢复 `4096` 后 `speech::reply_llm` **6 passed / 0 failed**。

## 4. 本地门控（2026-12-31）

- `NAI_AVATAR_PYTHON=E:/projects/nai/.nai-python/Scripts/python.exe cargo test --offline --locked -p nai-workbench-engine --lib`：**150 passed / 0 failed / 10 ignored**（较上轮 149 新增 1 条）。
- `cargo clippy --offline --locked -p nai-workbench-engine --lib --tests -- -D warnings`：0 警告。
- `rustfmt --edition 2021 --check apps/workbench-engine/src/speech/reply_llm.rs`：通过（未运行全仓 `cargo fmt --all`；`audio-cpal` 与 `engine/src/bin/av_clock_bridge.rs` 存在与本轮无关的既有格式差异）。
- 验收套件（带 `NAI_AVATAR_PYTHON` / `NAI_CONTRACT_PYTHON`）：**98 tests / 98 passed / 0 failed / 0 skipped**（含 `live-session-contract.test.cjs` 的 4096 合法断言）。
- 契约+平台套件：**306 tests / 306 passed / 0 failed**。
- 架构守卫 `node scripts/check-workbench-architecture.mjs`：通过（38 命令 / 历史面 490 路径）。
- OpenSpec `openspec validate --all --strict --no-interactive`：**207 passed / 0 failed**。
- `node scripts/check-acceptance-registry.mjs`：34 ACC，`passed=3 / blocked=1 / pending=30` 未改。
- 未改 schema/生成物，因此不涉及 schema 漂移重生成；桌面代码未改，未重跑桌面单测与 P3 真机脚本。

## 5. 边界与未变项

- 未修改操作员 `workbench.text_models`、`config.json`、`%LOCALAPPDATA%\nai-v561\nai.db`；未改命令面、权限表、proto、前端与 34 ACC。
- 真实模型真机验证仍停留在上一轮两场 30/30 的读数（默认 512 路径）；本轮只修复 2048/4096 配置被拒的契约一致性，**未**用真机重新验证「目录设为 2048/4096 时实时回答成功」，该场景由引擎校验单测与 `live-session` 契约测试覆盖。
- 前序残余问题均未变：短句 TTS 5 次塌缩（`WORKBENCH_ERROR_TRUNCATED`）与 `review_expired` 未起播原因未定位；CR-003/004 待规格裁定；CR-006 未复现；`ACC-V561-TTS-02` 待操作员试听 5 段 WAV；30 项 ACC 与 4 个活动实施包待真实平台场次。

## 6. CI 观测

- 代码提交 `98bca6d`（`fix(engine): align live reply output budget ceiling with live-session schema`）已推送，触发的 CI run `52849060217` 双平台 **`Success`**：`foundation (ubuntu-24.04)` 与 `foundation (windows-latest)` 均 `completed / success`（各 24 步，无失败步骤），run 于 `22:02:55Z` 开始、`22:25:06Z` 完成（约 22m 11s）。据此确认本轮 `reply_llm` 上限对齐（4096）在双平台门控通过；本报告与台账回填写入后续文档提交，不再改代码。
