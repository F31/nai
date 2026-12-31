# ADR 0219：依赖探测按 `BackendSpec` 定位 worker 后端

- 日期：2027-01-01
- 状态：已采纳
- 关系：延续 [ADR 0214](0214-in-process-frame-mapping-and-unsafe-adapter.md) 与 R1 第三刀 `BackendSpec`（[报告](../reports/2026-12-31-v61-r1-backend-spec.md)）

## 背景

R1 第三刀把「引擎启动哪个 avatar worker」收进了 `BackendSpec`：引擎与首配只看 `avatar-backend.json` 描述符解析出的 `{kind: isolated_worker, executable, entry}`，`live/control.rs` 与 `avatar/process.rs` 不再命名任何解释器。

依赖探测是另一套事实源：`crates/nai-runtime-core/src/dependency_probe.rs` 的 `python` / `torch` 两项仍读配置里的 `/avatar/worker_python`，缺省回退到 PATH 上的裸解释器名；`adapters/storage-sqlite::workbench_store::default_config` 仍默认写入 `"worker_python": "python"`。这个键没有任何引擎消费者——探测报 OK 并不代表引擎将要启动的那个隔离环境可用（探测可能落在系统 Python，引擎落在 FlashHead venv 或 `NAI_AVATAR_PYTHON` 指向的环境）。

## 决策

1. 探测的 `python` / `torch` 两项改为按 `BackendSpec` 定位：读取首次配置写出的 `<data_root>/cache/default-avatar.json`，取 `backend`（线上形态即 `BackendSpec`：`kind = isolated_worker`、`executable`、`entry`）；按与 `BackendSpec::validate` 相同的规则要求两者都是已存在的绝对路径文件；随后对 `backend.executable` 执行版本与 `torch` / CUDA 探测。
2. 不再读取 `avatar.worker_python`，也不再在缺省时回退到裸解释器名。描述符缺失、非法或文件不存在时，两项检查直接报 `Missing`（required），`fix` 指向 `scripts/avatar-backend.json` 与首次配置。
3. `workbench_store::default_config` 移除 `worker_python` 键；已有 `config.json` 里的该键变成无人读取的遗留字段（不改写操作员配置）。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 保留 `worker_python` 作为回退 | 第二事实源继续存在，探测结论可能与实际启动的环境不一致；R1 已经把解释器定位收敛到描述符 |
| 在 `nai-runtime-core` 复制 `scripts/avatar-backend.json` 的解析与三层候选探测 | 与桌面 `setup.rs` 的 `resolve_executable` 重复；且探测对象应是「将要启动的 worker」（其 `backend` 已解析定稿），而不是「现在能找出的某个解释器」 |
| 把描述符解析下沉到共享 crate 供 setup 与探测共用 | R2 推理后端去掉 Python 后整套候选探测会退役，现在抽象只是短期搬迁 |

## 代价与影响

- 新数据根在首次配置运行前，`python` / `torch` 两项报 `Missing`，`nai-probe --strict` 判 `Blocked`。这与事实一致：没有 `cache/default-avatar.json` 的 `backend`，数字人场次本就无法启动；修法是运行首次配置，而不是让探测替引擎猜一个解释器。
- 已有 `config.json` 里的 `worker_python` 保留在磁盘上但不再被读取；前端 `PYTHON_*` 阻断码与文案不变，探测项 id（`python` / `torch`）与标签不变。
- 探测只证明 `backend.executable` 能报版本并导入 torch/CUDA；不执行 `entry`，也不代表权重完整或场次可开播（`flashhead` 检查与 `Config::validate` 各自负责）。

## 未做（仍是候选）

- 肖像 / 素材导入收敛到 `nai-avatar-files`（`visual_settings` 仍自带 `validate_source`、`digest` 与 `characters` 表查询）。
- 试听 / 预览接 `stream_output::PreparedSession::play`。
