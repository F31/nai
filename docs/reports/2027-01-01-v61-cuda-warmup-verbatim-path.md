# V6.1 工作台：CUDA 模型预热失败（三重根因）修复

- 日期：2027-01-01
- 状态：三处根因已修复并验证；预热链路已推进至推理计算完成，READY 终态取证见遗留项
- 范围：数字人「准备」链路（FlashHead 隔离 worker 首次 CUDA 预热）

## 现象

操作员在工作台直播页点「准备」后显示：`CUDA 模型预热失败，数字人尚未就绪；请检查运行日志后重新准备，未自动重试。`（错误码 `CUDA_PREPARATION_FAILED`）

## 根因与修复（三重，逐层解锁后暴露）

### 1. verbatim 路径外泄 → MSVC C1083

- 证据链：数据根 `logs/operator-artifacts/session-*/prepare-1/worker.startup-failure.json`（`phase: READY_EVENT`）→ worker.log 尾部 `c1: fatal error C1083: 无法打开源文件: "\\cuda_utils.c"` → worker 配置 `temp_dir` 为 `\\?\C:\...`。
- 代码链：`DataRoot::open` 出于防穿越安全设计对数据根 `canonicalize()`（Windows 产生 `\\?\` 前缀）→ `process.rs` 把 `config.temp_dir` 原样写入 worker 的 `TEMP`/`TMP` → Python/Triton 把 `\\?\...` 源路径传给 `cl.exe` → C1083。
- 修复：`process.rs` 新增 `external_path()`，worker 全部路径类环境变量导出前剥离 verbatim 前缀；`setup.rs` 的 `default-avatar.json` `temp_dir` 写入前同样剥离（`plain_path()`）。安全检查已在 `DataRoot::resolve` 内完成，此为纯出口格式转换。

### 2. Triton 缓存并发竞态 → InductorError FileNotFoundError

- 证据：verbatim 修复解锁编译后，`triton_heuristics` 报 `FileNotFoundError: ...triton\T5FPJFF...\tmp.pid_41076_...\__grp__xxx.json`。
- 根因：triton 3.3.1 `FileCacheManager.put` 尾部 `os.removedirs(temp_dir)` **递归向上删除**；torch.compile 多线程并发编译同一哈希目录时，线程 A 的清理可删掉线程 B 的 `tmp.pid_*` 目录（连同哈希目录）。
- 修复：新增 `scripts/avatar_triton_cache_patch.py`，镜像 triton 3.3.1 `put` 实现但清理只 `shutil.rmtree(temp_dir)` 不递归；在两个 worker 入口（`flashhead_stream_worker.py`、`flashhead_resident_worker.py`）的 backend 构建前安装。
- 验证：6 线程 × 30 次并发 put——零错误、180 文件全落盘、零残留临时目录。

### 3. 首启编译预算不足 → WORKBENCH_ERROR_CANCELLED

- 证据：竞态修复后 worker 推进至 `__triton_launcher` 编译，仍被 240 秒 maintenance deadline 取消。
- 修复：`maintenance_timeout_ms` 240000 → 900000（15 分钟），同步放宽 `flashhead_stream_worker.py` 预算校验与 `worker.rs` 参数校验上限。编译缓存逐轮积累，后续会话远小于预算。

## 修复后预热链路实证（最新轮次）

- Triton `cuda_utils` 经 MSVC 编译成功；内核缓存 150+ 条目累积。
- 首步 denoise 28.3s（含编译）→ 后续 0.25s/step（缓存生效）。
- warmup 渲染完成 block 1、block 2 计算（denoise/VAE decode/motion encode 全部 CUDA 执行），`NAI_AVATAR_BLOCK_PROFILE` 在位。
- 全程无 InductorError、无 FileNotFoundError、无 startup-failure 工件。

## 门控

- engine 单测 145/0（含 `external_path_strips_verbatim_prefixes`；`avatar::raw` 两用例需 `NAI_AVATAR_PYTHON` 环境门控，非回归）、桌面 82/0、clippy 0、补丁并发测试如上。

## 遗留项

- harness 端 READY 终态取证未完成：warmup 渲染计算已完成后，watch 轮询的 `live_status` 未观察到 Prepared 终态（观察脚本 CDP 卡死，证据链断在事件推进层而非计算层）。操作员在工作台直接点「准备」即可现场验证；若仍显示未就绪，下一轮从「worker 已 emit READY 后 Rust 状态机推进」层排查。

## 经验

- 数据根 canonicalize 产生的 verbatim 路径只能用于 Rust 内部 I/O 与安全比较；凡导出到子进程环境、原生工具链命令行的路径必须经 `external_path()`/`plain_path()` 剥离。
- 新增导出路径的环境变量必须走 `external_path()`。
- 固定版本 venv 中的第三方库（triton）在多线程并发场景的清理语义缺陷，应在 worker glue 层补丁并附并发验证，不做 venv 原地改写。
