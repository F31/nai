# 2027-01-02 V6.1 schema 生成漂移收口：`config/avatar-worker.ts` 与 `config/live-session.ts`

## 结论

`cargo xtask schema --check` 恢复零漂移。两项既有漂移均因 schema 先行变更后未再生成 TS 派生类型，并非生成器缺陷。

## 根因

- `schemas/config/avatar-worker.schema.json` 在 `b9a7e74` 以 `backend` 对象（`kind/executable/entry`）取代 `python`，在 `871b42d` 移除 `mapping_reader`；`packages/contracts-ts/src/generated/config/avatar-worker.ts` 仍停留在 `7589955` 的旧形状。
- `schemas/config/live-session.schema.json` 已移除 `worker` 字段；对应 `live-session.ts` 仍保留 `worker: string`。
- 前端与工作台代码对旧字段无任何引用（仅错误码文案 `MAPPING_READER_MISSING` 保留），重新生成无需消费侧适配。

## 修复

- 运行 `cargo xtask schema` 重新生成四类派生契约；仅两份 TS 配置类型变化：`avatar-worker.ts` 改为 `backend` 对象并删除 `mapping_reader`，`live-session.ts` 删除 `worker`。
- Rust/C++/Python 生成物零变化，命令面、权限表、proto、前端协议均未触碰。

## 门控

- `cargo xtask schema --check`：无漂移（修复前报两项生成漂移）。
- `packages/contracts-ts` `tsc --noEmit`：通过。
- 契约测试 `schema.test.mjs`、`avatar-worker-steps.test.mjs`、`workbench-source.test.mjs`：36/36 通过。
- `node scripts/workbench-frontend.mjs`：构建成功（89 模块）。
- ACC 注册表保持 `34 ACC，blocked=1，passed=3，pending=30`。
- 本机 Windows symlink `os error 1314` 限制仍阻断 `cargo xtask check --profile workbench` 的 `rejects_symlink_escape_when_parent_exists`，不放宽断言。

## 遗留

- 30 分钟混合场 readiness、OBS/平台推流与 agnes-ai 账户侧 HTTP 500 仍待操作员现场验收；34 ACC 未放行。
