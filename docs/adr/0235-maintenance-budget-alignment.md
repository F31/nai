# ADR0235：维护 Operation 预算与隔离 worker 配置上限对齐至 900 秒

日期 2027-01-01，Accepted，取代 ADR0198 中「维护 Operation 最多 240 秒」的预算数值；原隔离与取消语义继续有效。仅覆盖隔离 worker 编译/首次 CUDA 预热/准备链路，不授予业务播放、实时或平台认证。

## 背景

2027-01-01 修复 CUDA 首启预热时，因 Triton 编译在 240 秒内无法完成，把 `cache/default-avatar.json` 的 `maintenance_timeout_ms` 从 240000 提高到 900000（15 分钟），并同步放宽了 `apps/workbench-engine/src/avatar/worker.rs::Config::validate`（1000..=900000）与 `scripts/flashhead_stream_worker.py` 的预算校验。但此前遗漏两处同源上限：

- `crates/nai-runtime-core/src/foundation.rs` 中 `Operation::maintenance` 与 `Operation::maintenance_child` 仍以 240000 为硬上限；
- `schemas/config/avatar-worker.schema.json` 中 `maintenance_timeout_ms.maximum` 仍为 240000。

结果：默认配置刷新后，私有视频控制辅助进程在 `apps/workbench-engine/src/live/control.rs::run_inner` 处理 `Prepare` 时调用 `Operation::maintenance(900000)` 返回 `InvalidArgument`，`?` 直接终止辅助进程；故屏幕面只看到监督器写入的 `SESSION_EXITED`，而不是正常的 `PREPARED` 或 `PREPARE_FAILED` 降级。

## 决策

1. `Operation::maintenance` 与 `Operation::maintenance_child` 上限由 240000 → 900000，并更新 `foundation.rs` 中对应的预算上界单测。
2. `schemas/config/avatar-worker.schema.json` 的 `maintenance_timeout_ms.maximum` 由 240000 → 900000；`tests/acceptance/avatar-worker-contract.test.mjs` 同步断言。
3. 业务与控制期限保持不变：`model_task` 45 秒、控制 4 秒、`prepared_playback` 120 秒、`new` 4 秒；维护 Operation 仍继承父取消/期限，仍禁止用于 store/control/model I/O。
4. 私有视频控制辅助进程在关键启动与准备阶段输出有界 stderr 诊断（`rejected at <stage>`、`writer rejected`、`input rejected`），使任何后续启动拒绝可在 `session.stderr.log` 直接定位，不再只显示 `SESSION_EXITED`。

## 后果

- 配置生成、schema、worker 预算校验与 Rust Operation 上限四者一致为 900000，消除「配置生效但运行期拒绝」的断层。
- ADR0198 的 240 秒数值条款被本 ADR 取代；其编译 worker 隔离、签名 Ready、静音预热与取消可抢占约束不变，不改写历史 ADR 文本。
- 真机一键开播已获得 `PREPARED → CONTENT_PREPARED → COMPLETED` 与设备样本/电平回执；本 ADR 不代表 OBS/平台推流、30 分钟混合场或 34 ACC 放行。
