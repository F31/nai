# 2027-01-01 V6.1 一键开播 `PREPARE_FAILED` → `SESSION_EXITED` 真机闭环

- 日期：2027-01-01
- 状态：根因修复并真机取得音画准备、设备电平与完播证据；ACC 保持 `3 passed / 1 blocked / 30 pending`
- 范围：一键开播音画准备链路（`--private-video-control`、默认配置生成、隔离 worker 进程边界、维护 Operation 预算）

## 现象与降级语义

操作员反馈：`画面准备失败（准备未完成，请检查本机模型、形象和运行环境。），已切换纯语音直播（无画面）。讲稿播报与弹幕互动见「实时互动」区。`

这不是文案错误：`apps/workbench-desktop/ui/night/api.ts` 将 `PREPARE_FAILED` 映射为该提示并列入 `AUDIO_LIVE_FALLBACK`；`session.tsx` 在 `KIND_FAILED` 且命中白名单时自动调用 `live_begin_audio`。`TTS_PREPARATION_FAILED` 不在白名单内。

## 逐层解锁的根因链

| 层级 | 现场证据 | 根因 | 修复 |
|---|---|---|---|
| 旧配置与探针 | `default-avatar.json` 17:11 为 `240000` 且含 `\\?\` verbatim 路径；`select_portrait` 报 `PYTHON_DEPS_MISSING`，同解释器 shell 探针全过 | `setup.rs` 未剥 verbatim 路径；桌面 `resolve_executable` 继承 Explorer 环境而 sealed worker 用 `env_clear`，二者不同构 | `setup.rs::probe` 改 sealed 白名单环境并输出三层退出码日志；`default_config_for_portrait` 所有导出路径 `plain_path()`；桌面 83/0/6 通过 |
| worker 进程边界 | `worker.startup-failure.json` `phase=READY_EVENT`、`exit_code=5`；`vswhere.exe` exit 5 | `process.rs` 旧配置路径未剥前缀；sealed 下 vswhere 不可用 | `process.rs` 对 executable/entry/config/upstream/PYTHONPATH/current_dir 全量 `external_path()`；`avatar_windows_compiler.py` 优先本地枚举 VS 安装目录 |
| 辅助进程启动拒绝 | `session.stderr.log`：`[private-video-control] startup rejected`，UI 5 秒内 `kind=8 SESSION_EXITED` | 配置文件临时路径仍含 `\\?\`；辅助进程早期 `Err(())` 静默退出且无阶段日志 | `workbench.rs` 打印身份不匹配与控制错误码；`control.rs` 加 `stage!`/`reject!` 阶段诊断与 `writer`/`input` 拒绝日志；`live-session.json` profile 写出前剥前缀 |
| 维护预算断层（最终根因） | `[private-video-control] rejected at maintenance_operation` → `loop terminated with error`；工件仅有 `idle-window-pixels.json`，无 `prepare-1` | 默认 `maintenance_timeout_ms=900000` 已生效，但 `Operation::maintenance` / `maintenance_child` 与 `avatar-worker.schema.json` 上限仍是 240000，导致 `InvalidArgument` | 见 ADR 0235：Rust 维护上限与 schema 统一 900000，业务/控制期限不变 |

## 真机验证证据

会话 `%LOCALAPPDATA%\nai-workbench\logs\operator-artifacts\session-1798818499051112500\`：

- `session.stderr.log` 为空（无 startup rejected、无阶段拒绝）；
- `prepare-1/tts-warmup.json`：`status=completed`、`elapsed_ms=746`、`samples=29215`、`model_api_calls=1`；
- `prepare-1/worker.log`：warmup block 1/2 与 business block 1–4 均出现 `NAI_AVATAR_BLOCK_PROFILE`，denoise/vae_decode/motion_encode 全 CUDA 执行，无 `startup-failure.json`；
- `content-2/standby.json`：768×768 静态待机哈希回执，`scope=session_private_static_standby_not_media_authority`；
- `play-3/sentence-1/report.json`：`status=completed`、`frames=127`、`shown_frames=127`、`device_first_played_ms=641`、`device_complete_ms=5707`、`output_peak_q16=13906`、`output_rms_q16=2875`、`played_samples=121467`；
- `live_status`：`kind=7 COMPLETED`、`visual_prepared=true`、`tts_prepared=true`、`content_prepared=true`、`worker_pid=15932`；界面显示「本段完成」「设备电平 峰值 -13.5 dBFS · RMS -27.2 dBFS」「设备采样 已播 121467 / 121467」「本段讲解已完成，设备样本已核对」，未触发纯语音降级。

## 门控

- `nai-runtime-core` 81/15 集成、0 失败；`nai-workbench-engine` 145/0/7（另有集成 14、6、25 等批全过，设置 `NAI_AVATAR_PYTHON`）；`nai-studio` 112/0；`nai-composer` 23/0；`nai-workbench-desktop` 83/0/6；`nai-llm-openai` 43/13/2/10；`nai-xtask` workbench_tests 1/0、deps 12/0；契约 296/0、验收 21/0、界面/跨语言 81/0/3 skip。
- clippy 8 个核心 crate `-- -D warnings` 0；前端构建成功；命令目录 39 条与权限表零漂移；架构守卫通过；凭据扫描 4015 文件 0 诊断；ACC 仍为 3/1/30。
- 本机受限项（不放宽断言）：`cargo xtask check --profile workbench` 在 `nai-foundation-sqlite::rejects_symlink_escape_when_parent_exists` 因 Windows symlink 权限 `os error 1314` 阻断；瞬时 `LNK1104` 按工程规则重试通过。
- `cargo xtask schema --check` 仍报既有两项生成漂移（`config/avatar-worker.ts`、`config/live-session.ts`）；本轮 schema 数值调整未新增漂移，属单独收口项。

## 遗留

- 30 分钟混合场 readiness、OBS/平台推流与 agnes-ai 账户侧 HTTP 500 仍需操作员现场验收；34 ACC 未因此轮真机单段证据放行。
