# 2027-01-01 V6.1 开播无反应诊断与 sealed worker 编译器发现修复

## 基本信息
- 故障时间：2027-01-01 22:42（操作员反馈）
- 现象：直播控制台点「开播」按钮无反应；界面显示「设备电平不可用 / 设备采样未回报」与「请先关闭直播纯语音接收并等待设备停止。」
- 影响范围：开播被状态门拒绝；数字人视频侧预热失败并回退纯语音

## 时间线与根因链
| 时间 | 事件 |
|---|---|
| 22:44 | CDP 只读抓取真实状态：`voice_mode=true`、`listening=true`（弹幕桥 8796 在线）、`narration={position:1,total:1,failure:null}`、`voice={busy:false,completed:false,code:PROCESS_FAILED}` |
| 22:45 | 执行 `live_inbox(stop)` 关闭纯语音接收 → `narration=null`、`voice_mode=false`；随后点击真实「开播」按钮 → `narration` 重建、`voice_mode=true`，`LIVE_VOICE_ACTIVE` 已消除 |
| 22:44–22:50 | 视频侧失败工件：`prepare-1` `WORKBENCH_ERROR_CAPABILITY_UNAVAILABLE` / `MODEL_PREPARATION_FAILED`；日志尾部为 `avatar_windows_compiler.py::discover_compiler` 调用 `vswhere.exe` 返回 exit 5；`prepare-2/3` 为 `WORKBENCH_ERROR_IO_FAILED`（exit 5）/ `PREPARE_FAILED` |
| 22:50 | 复现 sealed 环境：`os.environ` 清空后仅转发 `SystemRoot/WINDIR/PATH/CUDA_PATH` 时，vswhere 稳定返回 5（即使补满 `ProgramData`/`ProgramFiles` 等亦无效） |

## 两条界面提示的语义
- 「设备电平不可用」「设备采样未回报」：`level-model.ts` / `device-level` 契约的诚实显示——没有真实设备回执时不伪造电平与采样进度，**不是故障本身**，但与 `voice.code=PROCESS_FAILED` 相互印证当前无有效设备回报。
- 「请先关闭直播纯语音接收并等待设备停止。」：`api.ts` 对 `LIVE_VOICE_ACTIVE` 的中文映射。`begin_narration`（`workbench.rs:754`）与 `narration_available`（`workbench.rs:725`）在 `voice_mode || voice_busy() || narration.is_some()` 时直接拒绝开播；纯语音设备失败但 `narration` 未收尾，形成幽灵占用。

## 已实施修复
- `scripts/avatar_windows_compiler.py`：`discover_compiler()` 改为**优先本地枚举 VS 安装目录**（注册表 `SharedInstallationPath` + `ProgramFiles`/`ProgramFiles(x86)`，兼容 `<root>\VS\<year>\<edition>\VC\...` 与 `<root>\VS\<version>\VC\...`），vswhere 仅作异常回退且捕获 `CalledProcessError`，不再因 sealed 环境下 exit 5 直接崩溃。
- 验证：sealed 环境（仅转发原生编译器白名单变量）下 `discover_compiler()` 返回 VS 2022 Community `cl.exe` + 4 includes / 3 libraries；`tests/avatar_gemm_candidate_test.py` 4/4 通过；`py_compile` 通过。

## 恢复结果与遗留缺口
- **已恢复**：关闭纯语音接收后，真实「开播」按钮不再报 `LIVE_VOICE_ACTIVE`，进入播报流程（当前为纯语音回退）。
- **遗留 1（配置刷新）**：`cache/default-avatar.json` 仍是 17:11 旧文件（`maintenance_timeout_ms=240000`、`temp_dir`/`portrait` 为 `\\?\` verbatim 路径），因 `setup()` 在已有 `live-session.json` 时不再重生成默认配置。需成功走一次 `live_default_config(select_portrait/apply)` 刷新后才能让 900s 预算与路径剥前缀生效。
- **遗留 2（桌面进程 Python 探针）**：当前运行实例调用 `select_portrait` 时 `blocker=PYTHON_DEPS_MISSING`，但同一 `flashhead-venv` 解释器在 shell 中 wire / CUDA 三层探针均通过。下一步在桌面进程 `resolve_executable` 上补齐候选与 probe 退出码诊断日志，定位桌面环境下 wire probe 失败原因。
- **遗留 3（设备回报）**：真实声卡设备回执仍缺失，故电平/采样读数保持诚实不可用。

## 证据
- 诊断脚本：`target-windows/tmp/live-start-diag.mjs`、`live-start-recover.mjs`、`warmup-ready-watch.mjs`、`reapply-config.mjs`（不入库）
- 失败工件：`%LOCALAPPDATA%\nai-workbench\logs\operator-artifacts\session-1798814655968594300\prepare-{1,2,3}\`
