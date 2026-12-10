# V5.6.1 TTS audiocpp 后端切换与同场验收（2026-12-08）

## 范围

ADR 0209 / OpenSpec change `v561-tts-audiocpp-backend`：TTS 主链路从 cosyvoice
multipart（`/inference_zero_shot`，Python 容器）切换到 audiocpp 一次性合成
（`POST /v1/audio/speech`，GGUF CosyVoice3 q8_0，CUDA）。并入 workbuddy 评审第 1 项：
`Config` 并列 `Option<QwenVoice>`/`Option<AudiocppVoice>` 改为 tagged `ProviderSpec`
枚举，双 provider 并存与旧配置形状在解析期拒绝。

## 实测协议事实（2026-12-08，WSL ↔ audiocpp `/opt/audiocpp`）

- `POST /v1/audio/speech` `{"model":"cosyvoice3","input":"…","voice":"","language":"chinese","response_format":"wav"}`
  → 200 WAV RIFF PCM16 mono 24000Hz；冒烟 149804 字节 / 1.26s。
- `voice:""` 选择服务端 `default_voice_preset`；`GET /v1/audio/voices` 返回空表，
  故客户端拒绝非空 voice（具名 voice 实测 500）。
- `GET /health` → `{"status":"ok","backend":"cuda",…}`。

## 验证矩阵

| 检查 | 结果 |
| --- | --- |
| `cargo test --workspace --offline`（WSL，NAI_V561_PYTHON + 两个 engine env） | 1036 通过 / 0 失败 |
| `cargo xtask schema --check` | 无漂移（327 messages） |
| `node scripts/check-v561-registry.mjs` | 34 ACC（2 passed / 1 blocked / 31 pending，不变） |
| `cargo fmt --check` / `cargo clippy --workspace` | fmt 干净；clippy exit 0（3 个 clone-on-copy 警告在 codex 未提交段 `v561_audition_control.rs`，非本轮代码） |
| Windows desktop bin 测试（串行 `--test-threads=1`） | 47 通过 / 0 失败（含 voice_output 拓扑修正后的复跑） |
| Windows 前端 `node scripts/workbench-frontend.mjs` | 通过（EXIT=0） |
| audiocpp 冒烟（WSL curl + Windows 回环健康检查 + 独立 exe 冒烟） | 通过 |

### 并行测试抖动（既有，非本轮引入）

Windows desktop bin 测试在默认并行下出现过时序敏感失败（两次分别落在
`v561_danmaku_bridge::subscription_reconnect_revokes_stale_candidates` 与
`confirmed_faq::semantic::tests::loopback_adapter_sends_questions_and_keeps_answers_local`）；
单测连跑 5 次与全套件串行均全绿。判定为主机负载下的截止期抖动，与 TTS 改动无关；
后续可把时序敏感测试标记串行或放宽截止期。

## 既有破损修复（codex 未提交改动遗留）

- `xtask/tests/cli.rs`：`windows-local` profile 已退役（LEGACY_PROFILE_RETIRED），
  集成测试仍断言旧文案 "native Windows" → 更新断言并改名。
- `nai-workbench-host` engine/foundation 测试需要 `NAI_WORKBENCH_ENGINE` /
  `NAI_FOUNDATION_ENGINE` 指向新构建二进制 → 构建后 env 接入。
- `nai-media-core::window_preload` 夹具缺新契约字段 → `..Default::default()`。
- `nai-plugin-sdk` manifest 测试引用已转入 draft 的 `guard.check@1` → 改用
  `workbench.inspect@1`，新增 draft 不可协商回归测试。
- `v561_reply_llm` 测试未跟随回环 http 放宽 → 钉住新边界。

## 同场验收 run06（E:\projects\nai\target-windows\v60-same-room-acceptance-20261208-run06）

| 轮次 | 结果 | 说明 |
| --- | --- | --- |
| run-01 | 超时 | danmaku 事件流当时未监听（服务未启动） |
| run-02 | 收件/审核通过，TTS 失败 | event_id=36 收件 ✓、FAQ 精确命中 revision=1 ✓；`PROCESS_FAILED` 根因：harness 在 libtest 下 spawn 的试听子进程无法处理 `--private-audition-control` |
| run-03 | 超时 | 等待窗口内 danmaku 监控房间被切换（8686368525 → 45634139404），测试评论未出现 |
| run-04 | 超时 | 探针确认 8796 事件流对新订阅者正常投递（45s 内 12 条 EnterRoom），窗口内无测试评论 |
| run-05 | 构建期失败 | LNK1104：run-02 残留的 release exe 进程（PID 38416）占用；已清理（该瞬时占用为已知现象） |
| run-06 | 超时（600s/阶段） | 子进程拓扑已修正为生产同款（`nai-v561-audition-control.exe` + `nai-v561-stream-audio-output.exe`，独立冒烟通过）；窗口内事件流 840 条事件（含大量 Chat）但无测试评论——基础设施就绪，纯操作员缺位 |

### 验收 harness 拓扑修正

`v561_audition::Controller::new_embedded_trial` 要求子进程路径 == `current_exe()`，
在 `cargo test`（libtest）下永不成立——`--private-audition-control` 会被 libtest
拒绝。本轮在 `voice_output`（仅 `cfg(test)`）改为读取 `NAI_SAME_ROOM_PROGRAMS`
目录下的真实程序，走生产同款非嵌入拓扑：`nai-v561-audition-control.exe`
（`--config/--audio-output/--sealed-sentence`）+ `nai-v561-stream-audio-output.exe`。
每阶段评论等待窗口从 150s 放宽到 600s（操作员协调实测过短）。

## 后续（不在本轮）

- workbuddy 评审第 2-6 项：TtsProvider trait + 注册表、探测来源能力位、
  SsePcm 传输族（其「Qwen3 SSE 已实测」说法本仓库无证据，接入前须先补报告）、
  voice policy 入 profile（消除 tts.rs 的 protocol 特判）、可选 receipt。
- ACC-V561-TTS-01 需 run06 实机证据后方可登记；TTS-02..04 保持 pending。
