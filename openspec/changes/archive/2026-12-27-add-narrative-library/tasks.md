## 1. 纯内容库模块
- [x] 1.1 新增 `v561_narrative_library.rs`：实现 `LibraryStore` trait、授权目录受限扫描、正文归一化内容身份、版本复检、顺序/随机无放回/兴趣加权、轮次耗尽与 CAS 状态。
- [x] 1.2 虚拟时钟单测覆盖目录失效、同文多路径、随机轮次与跨场续讲、撤权与源文件改变、耗尽换轮/结束、最小断点、未知位置与迁移回滚。

## 2. 宿主接线与配置闭环
- [x] 2.1 新增设置键与 Tauri 命令，将授权目录管理、选材与断点提交接入 `Narration`/`advance_narration`，仅 `Complete` 提交，保留原手输文本入口。
- [x] 2.2 UI04 最小配置面：展示授权目录失效状态、策略与断点，允许添加/移除授权目录并重定位，不复制目录、不影响纯语音。

## 3. 验证与收口
- [x] 3.1 运行 fmt/clippy、桌面串行测试、`--smoke`、前端检查、`schema --check`、`check --profile workbench` 与 `check-v561-registry.mjs`，记录真实读数后勾选、归档（30 分钟真实连续纯语音场另按总规格 3.2 由操作员执行）。2026-12-27 实测：clippy 通过、桌面串行 165 passed / 0 failed / 6 ignored、隔离冒烟 READY、前端构建与检查通过、schema 35/327 无漂移、secrets 4007 文件 0 诊断、34 ACC 2/1/31；本机 `check --profile workbench` 仍因无 symlink 特权停在 `rejects_symlink_escape_when_parent_exists`（os error 1314，未放宽断言），CI run `51986407135` 双平台 step 12「Workbench engineering scope」同参通过；归档于 `openspec/changes/archive/2026-12-27-add-narrative-library/`。详见 `docs/reports/2026-12-27-v61-p2-archive.md`。
