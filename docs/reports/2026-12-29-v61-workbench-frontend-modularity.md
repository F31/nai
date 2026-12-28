# 2026-12-29 V6.1 夜航工作台前端组件化与轮询收口（阶段 5）

## 1. 目标与边界

按 [去版本化与架构重构规划](../architecture/studio-deversioning-and-modularity-plan.md) 阶段 5 执行纯重构：拆 `panels.tsx`、收 API 与轮询、按层拆 CSS。命令面（38 条）、后端契约、DOM 结构、文案与 34 ACC 均不变。

## 2. 提交

| 提交 | 内容 |
| --- | --- |
| `9ecc02b` | 新增 `ui/night/api.ts`（命令名常量、统一 `invoke`、错误码中文表与稳定契约出口）、`ui/night/usePolling.ts`；`core.tsx` 收敛为纯会话辅助，6 处深层相对导入改为 `@nai/contracts/studio/*`，5 处后端轮询改用 `usePolling`；架构守卫新增 `COMMANDS` 与命令目录一致性校验 |
| `3f6c6e3` | `panels.tsx`（2,947 行）按域拆为 11 个 ≤ 400 行文件 + 14 行 barrel；`schemas/workbench/commands.json` 的 `ui` 入口同步到新文件；4 个静态断言测试同步读取面（断言内容不变） |
| `094fb0b` | `ui/workbench.css`（43,643 B / 189 行）拆为 6 个按层叠顺序排列的文件 `ui/night/styles/{tokens,base,layout,responsive-legacy,night,panels}.css`，入口仅保留有序 `@import` |

## 3. 关键设计

- **命令名单一真源闭环**：`schemas/workbench/commands.json` → `api.ts::COMMANDS`（`CommandName` 联合类型，编译期约束 `invoke`）→ 各域面板的字面量调用 → `check-workbench-architecture.mjs::apiCommandErrors` 与 `uiDeclarationErrors` 双向核对。
- **依赖方向**：`api.ts`（原生桥 + 错误表 + 契约出口）← `core.tsx`（纯会话辅助）← 域面板 / `session.tsx` / 其他页面；消除跨目录 `../../../../packages/contracts-ts/src/generated/...` 深层导入。
- **轮询统一**：`usePolling` 提供可见性暂停、重叠保护、错误指数退避（上限 8 s）、卸载清理与首次立即执行。`session.tsx` 的 `live_status`（200 ms）、`PrivateTrial` 的 `trial_status`（250 ms）与 `bridge_status`（400 ms）、`FaqDrill`（1 s）、`UnattendedSafetyPanel`（1 s）均接入；`LiveInbox` 自带的 `nai-inbox-dirty` 事件 + 4 s 看门狗 + dirty 合并轮询保留（语义更精细），3 处本地计时 `setInterval` 不变。
- **CSS 按层叠顺序切分**：现有 543 个顶层规则块无域类名前缀且后写覆盖先写，按业务域重排会改变层叠。故按原顺序连续切为 tokens / base / layout / responsive-legacy / night / panels 六段，`workbench.css` 以同序 `@import` 串联。死选择器仅列候选，不删除（类名可能由 JS 拼接，静态匹配有误判风险）。

## 4. 读数与验证

| 项 | 读数 |
| --- | --- |
| `panels.tsx` | 2,947 行 → 14 行 barrel；11 个域文件 169–386 行（均 ≤ 400） |
| `ui/night` 总行数 | 6,913 → 6,980（新增 `api.ts` 224、`usePolling.ts` 63、barrel 14、拆分 import 头；无业务代码增加） |
| CSS 产物 | `workbench-CT3tAG2A.css` **41.20 kB / gzip 10.47 kB**，与拆分前哈希完全一致（字节等价、视觉零回归） |
| JS 产物 | `workbench-PhOFMwPC.js` 466.20 kB / gzip 144.44 kB（基线 465.86 kB / gzip 144.99 kB，gzip 略降） |
| `tsc --noEmit -p apps/workbench-desktop/tsconfig.json` | 通过（`strict` + `noUnusedLocals` + `noUnusedParameters`） |
| `node scripts/check-workbench-architecture.mjs` | 通过：38 条命令（注册 38 / manifest 38 / 授权 38 / 前端字面量 37），`COMMANDS` 与目录一致 |
| `node scripts/workbench-commands.mjs --check` | 通过：38 条命令、4 组权限无漂移 |
| `node --test tests/v561/*.test.cjs` | **71 passed / 0 failed**（原 70 + 新增 `apiCommandErrors` 单测 1） |
| 双宿主走查 `--host both` | **32/32 clean**，runtime exceptions 0 |
| 双宿主视口 `--host both` | **36/36 通过**，overflow/offscreen/occluded 0，runtime exceptions 0 |

## 5. 遗留与下一步

- CSS 死选择器清单待结合运行时 DOM 采样再做保守清理；本阶段不冒视觉回归风险。
- 阶段 6（P3）：常量模块收口（进程/管道/默认端口/轮询间隔/窗口标题去版本）、修读接口写库与命令级前后测量、抽 `scripts/lib/workbench-harness.mjs` 并改造巡检脚本，最终全量门控与双平台 CI。
