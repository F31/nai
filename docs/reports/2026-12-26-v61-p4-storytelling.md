# 2026-12-26 V6.1 P4 原创故事技能与点题投票

## 1. 范围与架构决策

实施包 `add-storytelling-skill` 对应总规格 P4 与 [ADR 0210](../adr/0210-v61-night-studio-director.md)，只写 C02 细化增量，跨阶段约束见 [V6.1 总规格](../../openspec/changes/implement-v61-night-studio/tasks.md)。

- **依赖倒置**：新增纯 Rust `v561_storytelling_skill.rs`，核心状态机只依赖 `StoryGenerator` 与 `StoryStore` 两个端口。生产适配器把生成器绑定到已激活的授权文本模型（`v561_faq::semantic::story_completion` 复用既有凭据、`Operation::model_task` 预算与 `nai_llm_openai` 有界调用，不自动重试），存储绑定到 `V561WorkbenchSetting::StorySkill` 的 CAS 设置；测试用内存实现与虚拟时钟。
- **逐段守门**：大纲与段落/语义句按字数估算时长（标点、空白不计，默认 16 字/秒），目标段长 20–40 秒、句长 3–8 秒；未通过审查的候选不进入预取槽、不写入段落、不产生播放候选。时长估算口径只在 `estimate_secs` 定义一次。
- **点题投票**：`propose_prompt` 只建立候选分支、不抢当前播放权；投票仅接受 `(platform, room, uid)` 齐备的可靠身份，截止前同身份改票覆盖旧票，只计最后一票且不含金额字段；平票、无有效票或已激活分支胜出均沿原分支。
- **版本与零出声**：采纳点题或撤销分支递增 `version`，清空唯一预取槽与在途请求登记表；旧分支迟到的 `submit_paragraph` 返回 `Ok(None)` 静默丢弃，旧 `take_prefetch` 与 `commit_played` 均被拒，已播历史按 `(branch_id, version, paragraph_index, sentence_index)` 追加且不可改写。
- **知识隔离**：故事状态机类型上不持有 FAQ、确认事实或记忆写入端口；额度耗尽或生成失败只返回 `UseAuthorizedFallback`（转 `NarrativeLibrary` 已授权备用内容）或 `EndGracefully`（有界收尾），未分类失败被拒绝。

## 2. 真实验证读数

| 检查 | 结果 |
| --- | --- |
| `cargo clippy --offline -j 1 --bin nai-v561-voice-workbench -- -D warnings`（含 `--tests`） | 通过 |
| 桌面工作台串行测试 | **119 passed / 0 failed / 6 ignored**（原 112 + P4 新增 7） |
| `cargo build --offline -j 1` + `--smoke --data-root <隔离根>` | 构建通过；`WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok`，退出码 0 |
| `node scripts/workbench-frontend.mjs` | 130 模块构建通过 |
| `vite build --config apps/workbench-desktop/vite.v561-voice.config.mjs` | 50 模块构建通过，产出 `target-windows/v561-voice-ui`；随后重建桌面二进制使内嵌 UI 生效 |
| `cargo xtask schema --check` | 无漂移（35 capabilities / 327 protobuf messages） |
| `cargo xtask check --secrets` | 通过，0 诊断产物 |
| `openspec validate --all --strict --no-interactive` | **201 passed / 0 failed**（新增 `add-storytelling-skill`） |
| `node scripts/check-v561-registry.mjs` | 34 ACC：2 passed / 1 blocked / 31 pending，未改动 |
| 新增文件 `rustfmt --edition 2024 --check` 与 `git diff --check` | CLEAN |

环境处置：Vite 首次构建因本地工具缓存 `node_modules/esbuild` 缺 `package.json` 报 `ERR_MODULE_NOT_FOUND`，从同版本 pnpm 存储恢复该文件后构建通过（gitignored 工具缓存，不改源码）。串行测试曾遇一次瞬时 `LNK1104`（无 incremental lock 报错），按环境瞬态直接重试全绿。本机 `cargo xtask check --profile workbench` 仍停在 symlink `os error 1314`（Windows 无特权、CI unix 分支已通过），断言未放宽。

## 3. 新增单测（虚拟时钟 / 纯宿主状态）

1. `outline_and_paragraph_gate_keeps_rejected_candidates_out`：句长与段长越界均被拒，段落列表保持为空且记录失败原因。
2. `same_uid_change_vote_counts_only_last_and_ignores_amount`：同 UID 改票只计最后一票，匿名票被拒，截止后采纳最高票候选并递增版本。
3. `tied_or_empty_vote_keeps_original_branch`：平票与无有效票均沿原分支，版本不变。
4. `vote_adoption_invalidates_old_prefetch_and_late_in_flight_result`：采纳点题后旧预取与在途请求清空，迟到结果静默丢弃，旧分支不能再记历史，已播历史保留。
5. `revocation_invalidates_prefetch_and_late_in_flight_result`：撤销活跃分支后旧预取、在途与新段落生成全部阻断。
6. `quota_exhaustion_falls_back_to_authorized_content_without_fact_writes`：额度耗尽与生成失败分流到授权备用或有界收尾，未分类失败拒绝，故事段落与历史均不写入。
7. `rollback_restores_previous_snapshot_and_rejects_incompatible_state`：CAS 回滚恢复上一份已提交快照，未知 `schema_version` 拒绝打开。

## 4. P3 提交与 CI 观测

- P3 提交 `f1d4f0cb521491a29ac56a0de353302fff0401bd`（`feat(v61): unify live interaction permit and playback receipt`），8 文件 / +425 −26，已推送 `c7e2895..f1d4f0c HEAD -> main`。
- CI run `51924796678` 完成态已回填至 [P3 实施记录](2026-12-26-v61-p3-interaction.md) §5：双平台 `completed/success`，完成态 2 次，40 位 `head_sha` 一致，22 步按名字全绿。
- P4 提交 `059c4bd`（`feat(v61): add C02 storytelling skill and topic voting`，11 文件 / +1796）已推送 `f1d4f0c..059c4bd HEAD -> main`。
- CI run `51928120629`：唯一查询参数 `cb=<纳秒>` + `Cache-Control: no-cache`，触发确认 `queued`、40 位 `head_sha=059c4bd0fdb662ac93a90eb23eefb07b50c7e763` 与推送 SHA 一致；后台稀疏观测于 09:51:48Z 读到 `completed/success`，jobs 端点双平台 `completed/success` 终态确认，观测窗口 25.1 分钟（09:27:05Z→09:52:13Z；第二次 detail 读数遇匿名配额限制未再轮询）。
- 按名字核对全部 22 步：`foundation (windows-latest)` 09:27:08Z→09:50:10Z、`foundation (ubuntu-24.04)` 09:27:09Z→09:38:18Z；Windows step 12「Workbench engineering scope」、14「Windows native engine and host」、15「Build V5.6.1 voice desktop frontend」、16「Windows independent desktop build and smoke」、17「OpenSpec validation」、18「Scan repository and diagnostics」全绿；Ubuntu step 12/13/17/18 全绿，平台专属步 skipped 符合预期。
- 34 ACC 仍 2 passed / 1 blocked / 31 pending；实施包未归档，真实生成场次与设备 `Complete` 自动归位缺口不变。

## 5. 未闭环与边界

- `add-storytelling-skill` 已勾 1.1/1.2/1.3/2.1/2.2；**2.3（获准本机真实生成场次）与 2.4（故事段出声复用导演许可并由设备 `Complete` 自动提交已播历史）未勾，实施包保持活动、未归档**。未配置授权文本模型时 UI 明确禁用生成动作，不编造故事内容，也不把虚拟时钟单测升级为真实生成验收。
- `orchestrate-live-interaction` 2.2（30 分钟真实混合场）、`introduce-live-director` 2.2/2.3、`add-narrative-library` 3.1 仍待操作员同场证据，实施包保持活动。
- 34 ACC 仍 2 passed / 1 blocked / 31 pending；真机 A–H 点验与资源前提未变。

## 6. 勘误 / 回填（2026-12-28 真机举证）

- 2026-12-28 新增 `scripts/check-v561-p4-story-real.mjs` 在真实桌面宿主（隔离 `--data-root`，`--smoke` 后仅播种默认根 `workbench.text_models` 453 B 激活 `agnes-2.5-flash`，3 次启动/3 次 `taskkill /T /F`（前两次后重启回读））执行，**`[p4] ok 103 checks; paragraph stage blocked: STORY_QUOTA_EXHAUSTED`**（详见 [P4 故事技能真机举证](2026-12-28-v61-p4-story-real.md)）。真实大纲三次成功（7/7/8 条）、投票改票/采纳/平票/活跃/无票/撤销/备用/回滚/重启逐字段保持/记忆与 FAQ 零写入均通过；`generate-paragraph` 真实调用 4974 ms 后被推理模型耗尽 1024 输出上限截断（`RESPONSE_TRUNCATED`→`STORY_QUOTA_EXHAUSTED`，同场三次大纲调用均成功）。**2.3 未勾、实施包保持活动未归档**；解除阻塞需授权放宽上限或改配非推理模型后重跑。
- 同轮修复段落提示词与既有闸门脱节（原「3–8 句×48–128 字」=144–1024 字/9–64 秒与 20–40 秒/320–640 字闸门冲突 → `story_paragraph_prompt()` 固定 5 句×64–72 字=320–360 字=20–25 秒），新增 `story_prompt_tests::story_paragraph_prompt_range_is_accepted_by_default_gate`；未放宽闸门、未改契约/34 ACC。
