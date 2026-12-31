# V6.1 R1 第三刀：`BackendSpec` 取代 `python` 字段与 Python 路径字面量

日期：2026-12-31　·　范围：`apps/workbench-engine/src/avatar/{worker,process,stream}.rs`、`live/{control,stream_output}.rs`、`speech/prepared_asset.rs`、桌面 `setup.rs` / `visual_settings/mod.rs`、`crates/nai-workbench-host/tests/live_native.rs`、`schemas/config/{avatar-worker,live-session}.schema.json`、示例与夹具、新增 `scripts/avatar-backend.json`
前序：[R1 第二刀：签名信封统一](2026-12-31-v61-r1-signed-envelope.md)

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 引擎配置 | `Config.python: PathBuf`，桌面写入 `"python": <解释器>` | `Config.backend: BackendSpec`，线上形态 `{"kind":"isolated_worker","executable":<可执行文件>,"entry":<入口文件>}`；`deny_unknown_fields` + 标签枚举拒绝旧 `"python"` 键与未知 `kind` |
| 进程启动 | `process::command(config, script, …)` 拼 `python <script> --config …`；`worker.rs`/`stream.rs` 各自校验脚本文件名必须是 `flashhead_resident_worker.py` / `flashhead_stream_worker.py` | `process::command(config, config_path, token, log)` 从 `config.backend.isolated_worker()` 取可执行文件与入口，`<executable> <entry> --config …`；引擎不再出现 `.py` 文件名白名单 |
| 场次 profile | `live-session.json` 必填 `worker` 路径，`live/control.rs` 校验并传给 `PreparedSession::prepare_in(config, worker, dir, op)` | `worker` 字段与校验删除（入口已收进 avatar 配置的 `backend.entry`）；`prepare_in(config, dir, op)`、`Resident::start(config, op, log)` |
| 桌面定位 | `setup.rs` 硬编码 `NAI_AVATAR_PYTHON`、两个 venv 解释器候选、`python.exe`、探测代码与 `scripts/flashhead_*.py` 路径；`visual_settings` 再查一次 `.py` | 新增 `scripts/avatar-backend.json`（`nai.avatar-backend.v1`）：环境变量名、相对候选、PATH 名、探测参数与三段探测代码、入口路径都在描述符里；`setup.rs` 的 `worker_runtime(root)` 读取并解析描述符、`resolve_executable` 逐层探测，`find_root` 以描述符 + `docs/jjf.jpg` 为根标记；`visual_settings` 复用 `worker_executable` / `worker_assets_ready` |
| schema / 夹具 | `avatar-worker` 必填 `python`；`live-session` 必填 `worker`；示例与契约夹具同旧形态 | 同步为 `backend` 对象、删除 `worker` 必填；验收契约新增断言旧 `worker` / `backend` 顶层键在 live-session 中被拒 |

错误码 `PYTHON_MISSING` / `PYTHON_DEPS_MISSING` / `PYTHON_CUDA_UNAVAILABLE` / `WORKER_MISSING` 保持不变，前端文案与依赖探测契约不动。

## 2. 关键实现事实

- **旧配置明确被拒**：新增引擎单测 `backend_descriptor_rejects_the_legacy_interpreter_field_and_non_files`：序列化结果含 `"backend":{"kind":"isolated_worker"` 且不含 `"python"`；四类坏形态（旧 `python` 键、未知 `kind`、缺 `entry`、多余 `args`）反序列化失败；相对可执行路径、缺失入口、缺失可执行文件均得 `InvalidArgument`。
- **Python worker 零改动仍可工作**：两个 worker 只从配置读取 `timeout_ms` / `maintenance_timeout_ms` / `portrait*` / 几何与缓存字段，不读取 `backend` 或旧 `python` 键；配置文件里多出的 `backend` 键由 `json.loads` 忽略。
- **信任边界说明**：删除了「入口文件名必须等于某个 `.py`」的白名单——这是 R1「引擎不出现 `.py` 字面量」的直接代价。被删的只是同用户配置文件内脚本名的字符串白名单（此前 `python` 字段本就可指向任意可执行文件，且 profile 的 `worker` 路径也可由同用户改写）；保留的校验是：`executable` 与 `entry` 都必须是绝对路径且为已存在文件。引擎仍以 `env_clear()`、一次性 token、签名控制信道与内存/时限预算启动隔离进程。
- **描述符是唯一 Python 依赖点**：`grep -n "python_executable\|\.py\"" apps/workbench-desktop/src apps/workbench-engine/src` 只剩 `avatar/raw.rs` 测试夹具 `tests/acceptance/avatar_stream_pipe_child.py`（`native_*` 测试，非配置路径）；描述符把解释器候选、PATH 名、探测命令与入口脚本集中到 `scripts/avatar-backend.json`，R2 替换为 Rust 推理后端时只改这一份数据与 `BackendSpec` 变体。
- **宿主原生测试同步**：`crates/nai-workbench-host/tests/live_native.rs` 的故障注入不再改写 profile `worker`，改为读 profile 的 `avatar_config`、把 `backend.entry` 指向 `tests/fixtures/prepare_failure/flashhead_stream_worker.py` 后写回临时 avatar 配置。该测试 `#[ignore]`，本轮只验证编译。

## 3. 证据

| 项 | 读数 |
|---|---|
| 引擎库单测 | **151 passed / 2 failed / 10 ignored**（2 项 `avatar::raw::native_*` 需本机 `NAI_AVATAR_PYTHON`，为既有环境边界，非本轮回归；较上一刀 150 +1） |
| 桌面 `--bins` | **77 passed / 0 failed / 6 ignored**（基线不变） |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **14/14** |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| 契约 + 平台矩阵 | **306/306** |
| 验收脚本 | **96 pass / 0 fail / 3 skip**（跨语言解释器未设） |
| OpenSpec | **207 passed / 0 failed** |
| clippy | 引擎 `--all-targets -D warnings` 0；workspace 默认目标 0；桌面 `--bins` 0 |

**未验证**（不宣称）：数字人端到端场次（需 GPU 与 `ACC-V561-SETUP-01` 内存前提）、`p3-trial`/`p3-perm`/`p3-llm`/`p3-bridge` 真机脚本、`#[ignore]` 的宿主原生故障注入测试只编译未运行。

## 4. 本轮未做 / 残余

- R1 最后一项：`packages/contracts-python` 的 9 个 `_pb2.py` 与 Python 跨语言用例仍需等 R2 推理后端路线（或 ADR 例外）成立后由 R3 下线；本轮未动。
- 残余「python」字样（非本轮范围）：`crates/nai-runtime-core/src/dependency_probe.rs` 读取持久化设置 `/avatar/worker_python` 并给安装提示，`adapters/storage-sqlite::workbench_store::default_config` 默认写入 `"worker_python": "python"`（属旧设置面 / 依赖探测，不在数字人启动链）；前端 `ui/night/api.ts` 的 `PYTHON_*` 错误文案保留。
- R1 判据中的「数字人短句在隔离 worker 下仍逐帧对齐」未在本机复跑，需真机场次。
- 后续：S1 `nai-composer` 抽取、S2 依赖倒置收口、S4 R2 推理 Rust 化、守卫补强（去 Python 字面量 / 全仓零 `unsafe` 除共享内存适配器）。
