# V6.1 依赖探测对齐 `BackendSpec`：探测检查引擎真正启动的 worker

日期：2027-01-01　·　范围：`crates/nai-runtime-core/src/dependency_probe.rs`、`adapters/storage-sqlite/src/workbench_store.rs`、新增 [ADR 0219](../adr/0219-probe-follows-backend-spec.md)
前序：[R1 第三刀：`BackendSpec` 取代 `python` 字段](2026-12-31-v61-r1-backend-spec.md)、[清理第二批](2026-12-31-v61-cleanup-batch-two.md)

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| worker 解释器来源 | `dependency_probe.rs` 读 `/avatar/worker_python`，缺省回退到 PATH 上的裸解释器名 | 读 `<data_root>/cache/default-avatar.json` 的 `backend`（即引擎的 `BackendSpec`），要求 `kind = isolated_worker` 且 `executable` / `entry` 均为已存在的绝对路径文件，再对 `backend.executable` 做版本与 `torch` / CUDA 探测 |
| 描述符缺失的处理 | 回退到裸解释器名继续探测 | 两项检查直接报 `Missing`（required），`fix` 指向 `scripts/avatar-backend.json` 与首次配置 |
| 默认配置 | `default_config` 写 `"worker_python": "python"` | 不再写该键；已有 `config.json` 中的旧键成为无人读取的遗留字段（不改写操作员配置） |
| 探测项接口 | `check_python(&Value)` / `check_torch(&Value)` | `check_python(&Path)` / `check_torch(&Path)`（按数据根读 avatar 配置）；`probe(root, config)` 签名不变 |

## 2. 关键实现事实

- **同一份事实源**：`cache/default-avatar.json` 是桌面首次配置由 `scripts/avatar-backend.json` 解析后写出的文件，其 `backend` 字段就是引擎 `avatar/worker.rs` 反序列化的 `BackendSpec`；引擎启动时 `Config::validate` 要求 `executable` 与 `entry` 都是已存在的绝对路径文件，探测按同一规则检查，因此探测通过意味着引擎将要启动的那个环境可执行、可导入 `torch`。
- **不再替引擎猜解释器**：删除 `unwrap_or("python")` 回退后，新数据根在首次配置运行前 `python` / `torch` 报 `Missing`，`nai-probe --strict` 判 `Blocked`——与「没有 `backend` 就开不了数字人场次」一致；修法是运行首次配置，而不是让探测指向系统解释器。
- **探测边界不变**：只证明 `backend.executable` 能报版本并导入 `torch` / CUDA；不执行 `entry`、不解码权重、不代表场次可开播（`flashhead` 检查与 `Config::validate` 各自负责）。`obs_running()` 与 `probe` / `ProbeReport` 结构、探测项 id（`python` / `torch`）与标签、前端 `PYTHON_*` 阻断码与文案均未改。
- **单测**：新增 `worker_backend_follows_the_backend_spec_in_the_avatar_config`（无 avatar 配置时 `worker_backend` 报缺且 `check_python` / `check_torch` 为 `Missing`、`fix` 指向描述符；写入合法 `backend` 后解析出可执行文件与入口）与 `worker_backend_rejects_legacy_keys_and_non_files`（旧 `{avatar:{worker_python:…}}` 形态缺 `backend`、未知 `kind`、可执行文件不存在、入口为相对路径四类均被拒并带出字段名）；`workbench_store::creates_single_root_and_default_config` 增加 `avatar.worker_python` 不再写入的断言。
- **未触碰**：`probe` bin（`apps/workbench-engine/src/bin/probe.rs`）、`setup.rs` 的描述符解析、`avatar/worker.rs` 的 `BackendSpec`、proto、命令面、权限表、前端、操作员现有配置与真实 TTS/FlashHead 环境。

## 3. 证据

| 项 | 读数 |
|---|---|
| `nai-runtime-core --lib` | **80 passed / 0 failed**（较上轮 78 增加 2 个新用例） |
| `nai-foundation-sqlite --lib` | 212 passed / 1 failed（`rejects_symlink_escape_when_parent_exists`，既有 symlink 权限边界，非本轮回归） |
| `nai-workbench-engine --lib` | 133 passed / 2 failed / 7 ignored（2 项 `native_*` 缺 `NAI_AVATAR_PYTHON` 的既有边界，基线不变） |
| clippy | `--workspace --all-targets -D warnings` 0；桌面 `--bins` 0 |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **17/17** |
| 依赖边界 | 18 个 workspace 包通过 |
| 契约 + 平台矩阵 | **273/273 + 23/23 = 296/296** |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| 改动文件 rustfmt | 通过 |

**未运行（不宣称通过）**：`cargo xtask test --suite contracts` 与 `schema --check`（本机缺 protoc 3.21.12）、验收 Python 套件、`p3-*` 真机、数字人端到端场次、CI 结果。

## 4. 未做 / 后续

- 本项是「把在用功能迁到新抽象」的第一项；同属该类的另两项仍未开始：
  - **肖像 / 素材导入收敛到 `nai-avatar-files`**：`visual_settings` 仍自带 `validate_source`（PNG/JPEG、20 MB）、`digest` 与 `characters` 表查询，而 `nai-avatar-files::photo` 是 JPEG、8 MB、内容寻址的 `avatar-photos/<sha>.jpg`。收敛需要先裁定是否放弃 PNG 准入、是否保留 20 MB 上限与现有 `characters` 行格式（或扩展 `nai-avatar-files` 的准入面），并同步界面阻断码与既有单测。
  - **试听 / 预览接 `stream_output::PreparedSession::play`**：试听仍走独立的 `audition_control` 子进程与 `audio::stream_audio::audition_plan_in_task`，带自己的停止/撤销协议与宿主 `audition_supervisor`；接入需同时改动引擎、`nai-workbench-host` 与桌面命令面。
- `check_flashhead` 仍读 `config.json` 的 `/avatar/model_dir`（相对数据根），而引擎实际使用 `avatar` 配置里的绝对 `model_dir`；对齐属于同一思路的下一处，但会改变探测目录语义，未并入本轮。
