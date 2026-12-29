/// Node 测试文件的**可达性闭世界**：仓库里每个测试文件 MUST 被某个**登记站点**覆盖。
///
/// 这个模块存在的理由：门控是靠**逐条列举**（`engineering_checks` 里手写 `node --test <path>`）
/// 加**两个 glob**（`tests/ui/*.test.mjs`、`apps/workbench-desktop/tests/*.test.mjs`）把测试接上电的。
/// 「列举」的盲区恰好是**它的补集**：往仓库里放一个 `tests/kernel/foo.test.mjs`，**没有任何地方
/// 会注意到它**——`cargo xtask check --profile full` 照样 `EXIT=0`、目标数不变、用例数不变。
///
/// 实测（W84 探针）：一个**已在 `.git/index` 里**、含 `assert.fail(...)` 的测试文件放进
/// `tests/kernel/`，**完整门控仍然全绿**，且该文件的用例名在门控日志里**零出现**。
/// ⇒ 与「未登记 = 不跑」不同，这里是**静默的不跑**：没有任何信号，连「忽略了一个文件」都没有。
///
/// 于是补法与 W81／W82 同形：给「哪些测试文件在跑」补一条**闭世界**——
/// **在册（已跟踪）的测试文件 == 覆盖集 ∪ 未覆盖台账**，且两者**不相交**。
///
/// 三条纪律照抄自前轮：
/// 1. **覆盖集由 marker 原文解析得出，MUST NOT 另行声明**（W80：手写的那一份会漂移）。
///    `TEST_REGISTRATION_SITES` 只登记「站点在哪里、写了什么」，覆盖集是**算出来的**。
/// 2. **「已声明」≠「已执行」**（W75）：站点声明的 marker MUST 在其 host 里**逐字存在**，
///    否则它是一条**假契约**——名字在表里，线上什么都没有。
/// 3. **闭世界 MUST 在每个层级上成立**（W82）：文件之上还有**扩展名**这一层。
///    只认 `.test.mjs` 而不管「有没有别种测试扩展名」，等于把盲区搬到更少人看的一层。

/// **被识别的测试文件扩展名**。逐字写死，MUST NOT 由「仓库里现有文件」派生——
/// 派生出的「现有扩展名 == 清单」是恒真式。
///
/// 现行仓库有两种被识别扩展名：`.test.mjs`（契约定向）与 `.test.cjs`（V5.6.1 界面/契约，
/// `node --test tests/v561/*.test.cjs`）。新增一种扩展名会被 `extensionErrors` 具名点名，
/// 而不是静静地不被任何站点扫到。
export const TEST_EXTENSIONS = ['.test.mjs', '.test.cjs'];

/// **具名扩展名豁免**：看起来像测试、但**不属于**任何 node 测试域的文件。
/// 与台账同一条纪律：每条 MUST 带理由，且 MUST 至少命中一个已跟踪文件（过期豁免立刻红）。
export const TEST_EXTENSION_EXEMPTIONS = {
  '.test.ps1': 'PowerShell 验证夹具（tests/v561/obs-recording-*.test.ps1）在 Windows 上手工运行，不属于任何 node 测试/门控层',
};

/// 站点所属的**门控层级**。闭集，理由与 `DISPOSITIONS` 一致：让「这个站点在哪儿跑」可判定。
/// - `workbench`：`xtask/src/lib.rs::workbench_checks`（原 `portable`/`full` 两档已并入）；
/// - `ci`：不在 `workbench_checks` 里，只由 CI 工作流步骤经 xtask dispatch 跑。
export const TEST_TIERS = ['workbench', 'ci'];

/// **登记站点**：一个「在某处把某组测试接上电」的**具体落点**。
///
/// 每条 `{id, host, marker, base, tier}`：
/// - `host`：写有该引用的**文件**（相对仓库根）；
/// - `marker`：MUST 在 `host` 里**逐字出现**的字符串（这是「已声明」的凭据）；
/// - `base`：`marker` 里的相对路径所**相对**的目录（`package.json` 的 glob 是相对该包目录的）；
/// - `tier`：∈ `TEST_TIERS`。
///
/// **逐字写死**：这份表是「站点在哪里」的**独立声明**。覆盖集由它**解析**得出，因此
/// 「表被删空 ⇒ 覆盖集为空 ⇒ 闭世界全红」是**想要的**方向（而不是恒真）。
export const TEST_REGISTRATION_SITES = [
  {
    id: 'xtask-workbench-source',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/workbench-source.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-foundation',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/foundation.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-preparation',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/preparation.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-publication',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/publication.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-ci',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/workbench-ci.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-archived-proposal',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/archived-proposal.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-avatar-worker-steps',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/avatar-worker-steps.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-doc-links',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/doc-links.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-gate-coverage',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/gate-coverage.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-npm-scripts',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/npm-scripts.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-pending-registration',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/pending-registration.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-personal-live-policy',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/personal-live-policy.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-personal-policy-migration-journal',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/personal-policy-migration-journal.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-schema',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/schema.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-spec-merge',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/spec-merge.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-step-config',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/step-config.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-step-overlap',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/step-overlap.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-step-target',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/step-target.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-tier-payment',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/tier-payment.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-workflow-triggers',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/workflow-triggers.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-workflow',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/workflow.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    id: 'xtask-workbench-xtask-commands',
    host: 'xtask/src/lib.rs',
    marker: 'tests/contracts/xtask-commands.test.mjs',
    base: '.',
    tier: 'workbench',
  },
  {
    // `test --suite contracts`（CI Linux-only 步）→ dispatch arm `schema::contracts(root)`
    // → `schema.rs` 里的 `tests/contracts/workbench-interop.mjs`（三语言往返夹具）。
    // 这个文件不在 `workbench_checks` 里 ⇒ 是真正的 ci 层站点。
    id: 'xtask-contracts-interop',
    host: 'xtask/src/schema.rs',
    marker: 'tests/contracts/workbench-interop.mjs',
    base: '.',
    tier: 'ci',
  },
];

/// **未覆盖台账**：**在册**（已跟踪）却**不被任何站点覆盖**的测试文件，每条必须带**理由**。
///
/// 为什么是台账而不是「豁免名单」：台账**不是豁免**（要对得上、要相称、要自清理）。
/// `reachabilityErrors` 会验证每条**确实**未被覆盖——一条已经可达的条目会**立刻红**
/// （否则台账会变成「加进去就再也不用管」的垃圾桶）。
///
/// 现行台账记录三类事实（2026-12-29 P6 接线后）：① `descriptor.test.mjs` 需要 protoc 3.21.12
/// 与编译产物，留在 CI 的 contracts 套件；② 历史/手工套件（`tests/legacy`、`tests/platform`、
/// `tests/registry.test.mjs`）未被工程门控接线；③ V5.6.1 验收/界面套件由人工命令运行、
/// 不属于工程门控。全部条目按路径逐条列出，以便每接一条站点就删掉对应条目（自清理）。
/// 空台账是**合法**的，但它使「两集不相交」退化成恒真——因此本条**必须**与「覆盖集非空」
/// 这条断言**成对**存在。
export const LOCALLY_UNREACHABLE = [
  {path: 'tests/contracts/descriptor.test.mjs', reason: 'needs protoc 3.21.12 and generated artifacts; not wired into workbench_checks or the contracts suite yet'},
  {path: 'tests/legacy/v311/registry.test.mjs', reason: 'archived V4.8 registry test kept as a historical snapshot; not part of any current gate'},
  {path: 'tests/platform/platform-matrix.test.mjs', reason: 'V4.3 platform-matrix contract left outside workbench_checks after the workbench gate convergence; pending re-wire or retirement'},
  {path: 'tests/registry.test.mjs', reason: 'V4.8 access-registry suite; the current access source is tests/v561/registry.yaml checked by scripts/check-v561-registry.mjs; not wired into workbench_checks'},
  {path: 'tests/v561/avatar-stream-contract.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/avatar-worker-contract.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/douyin-comment-fixture.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/experience-budget.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/fresh-reply-budget.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/prepared-asset-contract.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/prepared-plan-budget.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/prepared-soak-budget.test.mjs', reason: 'V5.6.1 contract/budget suite run manually via node --test tests/v561/*.test.mjs; not part of workbench_checks or CI'},
  {path: 'tests/v561/continuous-audio-contract.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/cosyvoice-stream-contract.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/device-level-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/gift-trial-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/leave-guard-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/live-session-contract.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/live-workbench-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/local-wait-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/persona-trial-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/policy-revision-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/policy-trial-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/question-task-codec.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/request-ledger-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/skills-model-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/standby-stop-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/studio-closure-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/task-routing-settings-ui.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/voice-desktop-boundary.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
  {path: 'tests/v561/workbench-architecture.test.cjs', reason: 'V5.6.1 UI/contract suite run manually via node --test tests/v561/*.test.cjs (NAI_CONTRACT_PYTHON); not part of workbench_checks or CI'},
];

/// 站点表里**无通配**的 marker 所指向的路径（已按 `base` 还原成仓库相对路径）。
///
/// **为什么它在这里**：站点表是「某个测试文件在哪里被登记」的**单一真源**。用例若想构造一个
/// 「站点表已被完全兑付」的已跟踪路径集，就必须**遍历站点表自己的键**（W101 纪律：
/// 「同族手写清单 ⇒ 判据 MUST 遍历对象自己的键、覆盖全部在册对象」），
/// MUST NOT 只补自己那一轮新增的那一个文件。
///
/// **实证**：W99 / W100 / W101 三轮各自都踩过这个坑——每新增一个站点，就会让**上一轮**用例
/// 手写构造的前提**失效**（W101 实测一次让三条既有用例变红：`registry` / `tier-payment` /
/// `step-config` 的可达性正向前提）。跟着站点表走，这类失效就不会再发生。
///
/// ⚠️ **它不是判据、也不自我满足**：「一个站点覆盖不到任何已跟踪文件 = 谎言」这条由
/// `tests/registry.test.mjs` 的 F0 用**真实** `.git/index` 验，构造出来的集合只用于
/// 「判据 A 不读对象 B」这类**正交性**用例的前提。
export function declaredMarkerPaths(sites = TEST_REGISTRATION_SITES) {
  const out = new Set();
  for (const site of sites) {
    const marker = site?.marker;
    if (typeof marker !== 'string' || marker === '') continue;
    if (marker.includes('*') || marker.includes('?')) continue;
    const base = typeof site.base === 'string' && site.base !== '.' && site.base !== '' ? `${site.base}/` : '';
    out.add(`${base}${marker}`);
  }
  return [...out];
}

/// 「看起来像测试」的判定：文件名里的 `.test.` 或 `.spec.` 段（点号分隔）。
///
/// ⚠️ 旧式 `-test.md` / `-spec.md` 报告标题**不是**测试（它们曾被误判成扩展名违规）；
/// 用 `.` 作为分隔符把「带 test 字样的文档」排除在测试域之外。它比 `isTestFile` **宽**——
/// 宽出来的那一块正是**扩展名层的补集**：`foo.test.ts` 会被 `looksLikeTest` 抓到、
/// 却不被 `isTestFile` 认，于是被点名。
function looksLikeTest(filePath) {
  return /\.(?:test|spec)\.[^/]+$/.test(filePath);
}

/// `filePath` 是否为一个**被识别的**测试文件（扩展名 ∈ `TEST_EXTENSIONS`）。
export function isTestFile(filePath) {
  return TEST_EXTENSIONS.some(extension => String(filePath).endsWith(extension));
}

/// 把 `marker` 展开成「匹配哪些**已跟踪**路径」的判定。纯函数：只看 marker 与 base。
/// - 无通配 ⇒ `kind: 'file'`，只匹配**恰好** `base/marker`；
/// - 含 `*`／`?` ⇒ `kind: 'glob'`，`*` 不跨 `/`（与 shell 的 `*` 语义一致）。
export function markerMatcher(site) {
  const base = site.base === '.' || site.base === '' ? '' : `${site.base}/`;
  const target = `${base}${site.marker}`;
  if (!/[*?]/.test(site.marker)) {
    return { kind: 'file', target, matches: filePath => filePath === target };
  }
  const pattern = target
    .replace(/[.+^${}()|[\]\\]/g, '\\$&')
    .replace(/\*/g, '[^/]*')
    .replace(/\?/g, '[^/]');
  const regexp = new RegExp(`^${pattern}$`);
  return { kind: 'glob', target, matches: filePath => regexp.test(filePath) };
}

/// 一个站点在**已跟踪路径集**上覆盖到的全部文件。
///
/// 刻意**不**用 `readdir`：覆盖集必须按**仓库成员**（`.git/index`）计算，与工作区里
/// 有无散落文件无关（W75 的仓库范围纪律）。这同时让「未跟踪的探针文件」不参与覆盖集。
///
/// ⚠️ 这条只回答「**已承诺**的东西谁覆盖它」（W135 补注）。「**即将承诺**却没人登记」
/// 是另一半，由 `pendingRegistrationErrors` 判——`git add -A` 会把未跟踪且未被忽略的
/// 文件收进提交，那一半对这里**结构性不可见**。
export function resolveSite(site, tracked) {
  const matcher = markerMatcher(site);
  return [...tracked].filter(filePath => matcher.matches(filePath)).sort();
}

/// 「待登记」的那一半：**未跟踪且未被忽略**的 test-like 文件（= 提交集 \ 索引集）。
///
/// 返回 `{scanned, candidates}` 而不是裸数组：「一个都没扫到」与「扫到了但都合格」是两件事，
/// 前者必须被清点成 `0` 再判，MUST NOT 短路成跳过（W135 的空集纪律）。
export function pendingTestFiles(present, tracked) {
  const scanned = present.size;
  const candidates = [];
  for (const filePath of present) {
    if (tracked.has(filePath)) continue;
    if (!looksLikeTest(filePath)) continue;
    candidates.push(filePath);
  }
  return { scanned, candidates: candidates.sort() };
}

/// **补集判据**：一个已经在工作区、且 `git add -A` 会收进提交的测试文件，MUST 已经被某个
/// 登记站点覆盖（W135）。
///
/// 它守的是 W134 实测过的那个缺陷：新测试文件**未登记**、且还没 `git add` ⇒ `.git/index` 里没有
/// ⇒ `reachabilityErrors` 的闭世界**看不见它** ⇒ 本机门控全绿、CI 一 checkout 就红
/// （run `39016233527` 两平台 `failure`，170 秒早退）。
/// ⇒ 覆盖集与补集是**同一件事的两半**：`reachabilityErrors` 判「已承诺的谁覆盖它」，
/// 这里判「即将承诺的有没有人登记」。两条合起来才是完整的提交集。
///
/// `deps`：
/// - `present`：**未跟踪且未被忽略**路径的 `Set`（来自 `readUntrackedPaths`）；
/// - `tracked`：**已跟踪**路径的 `Set`（来自 `readTrackedPaths`）——用来断言两集真的不相交；
/// - `sites`：站点表（默认 `TEST_REGISTRATION_SITES`）。
export function pendingRegistrationErrors(deps = {}) {
  const { present, tracked } = deps;
  const sites = deps.sites ?? TEST_REGISTRATION_SITES;
  const errors = [];

  if (!(present instanceof Set)) {
    errors.push('pending registration requires the untracked-path set and it was not provided');
  }
  if (!(tracked instanceof Set)) {
    errors.push('pending registration requires the tracked-path set and it was not provided');
  }
  if (errors.length > 0) return errors;

  // **补集必须真的是补集**：调用方若把整个提交集塞进来，这里会与闭世界重复判同一批文件
  // ——「同一件事 MUST NOT 两处定义」的另一面。
  const overlap = [...present].filter(filePath => tracked.has(filePath));
  if (overlap.length > 0) {
    errors.push(
      `the pending set overlaps .git/index at ${JSON.stringify(overlap.slice(0, 3).sort())}` +
        `${overlap.length > 3 ? ` (and ${overlap.length - 3} more)` : ''} — pending means "not yet in the index"; ` +
        'passing the whole commit set here would judge the same files twice',
    );
  }

  const { candidates } = pendingTestFiles(present, tracked);
  for (const filePath of candidates) {
    if (!isTestFile(filePath)) {
      const tail = filePath.slice(filePath.lastIndexOf('.'));
      errors.push(
        `test-like file ${filePath} is about to be committed with extension ${tail}, which is not one of ` +
          `${TEST_EXTENSIONS.join(', ')} — a test extension nobody scans is a blind spot`,
      );
      continue;
    }
    const covered = sites.some(site => markerMatcher(site).matches(filePath));
    if (!covered) {
      errors.push(
        `test file ${filePath} is in the working tree but not in .git/index, and no registration site covers it — ` +
          'the closed world only reads the index, so until it is registered this file runs nowhere locally and ' +
          'the gate stays green while CI turns red on the very first checkout: register it in ' +
          'TEST_REGISTRATION_SITES, add its gate line, and `git add` it in the same commit',
      );
    }
  }

  return errors;
}

/// 站点表自身的一致性。与 `shapeErrors()` 同一条纪律：挡的是**未来某次合法编辑**
/// 造成的**静默失去覆盖**，而不是当前的错。
export function siteShapeErrors(sites = TEST_REGISTRATION_SITES) {
  const errors = [];
  const seenIds = new Set();
  const seenHostMarker = new Set();
  for (const site of sites) {
    if (typeof site.id !== 'string' || site.id.length === 0) {
      errors.push('a registration site has no id');
      continue;
    }
    if (seenIds.has(site.id)) {
      errors.push(`registration site id ${site.id} is declared twice`);
    }
    seenIds.add(site.id);

    if (typeof site.host !== 'string' || site.host.length === 0) {
      errors.push(`site ${site.id} has no host — a site with no file cannot be verified`);
    }
    if (typeof site.marker !== 'string' || site.marker.length === 0) {
      errors.push(`site ${site.id} has no marker — a declared site with nothing written is a lie`);
    }
    if (!TEST_TIERS.includes(site.tier)) {
      errors.push(
        `site ${site.id} has tier ${JSON.stringify(site.tier)} which is not one of ${TEST_TIERS.join(', ')}`,
      );
    }
    const key = `${site.host}\u0000${site.marker}`;
    if (seenHostMarker.has(key)) {
      errors.push(`site ${site.id} duplicates the host+marker of another site — one is redundant`);
    }
    seenHostMarker.add(key);
  }
  return errors;
}

/// **扩展名层的闭世界**：每个**看起来像测试**的在册文件，其扩展名 MUST ∈ `TEST_EXTENSIONS`。
/// 一个新扩展名（`foo.test.ts`）若不被认，它既不在覆盖集里、也不在台账里 ⇒
/// 上一层的闭世界对它**看不见**。这条断言把它挡在门外并指名。
export function extensionErrors(tracked, extensions = TEST_EXTENSIONS, exemptions = TEST_EXTENSION_EXEMPTIONS) {
  const errors = [];
  const used = new Set();
  for (const filePath of tracked) {
    if (!looksLikeTest(filePath)) continue;
    if (extensions.some(extension => String(filePath).endsWith(extension))) continue;
    const tail = String(filePath).slice(String(filePath).lastIndexOf('.'));
    const exemption = Object.keys(exemptions).find(key => String(filePath).endsWith(key));
    if (exemption !== undefined) {
      used.add(exemption);
      continue;
    }
    errors.push(
      `test-like file ${filePath} has extension ${tail}, which is not one of ${extensions.join(', ')} — a test extension nobody scans is a blind spot`,
    );
  }
  for (const [extension, reason] of Object.entries(exemptions)) {
    if (typeof reason !== 'string' || reason.trim() === '') {
      errors.push(`the extension exemption ${extension} carries no reason — an exemption without a reason is a blind spot`);
    }
    if (!used.has(extension)) {
      errors.push(
        `the extension exemption ${extension} matches no tracked file — a stale exemption hides the extension that now exists`,
      );
    }
  }
  return errors;
}

/// 主判据。入参显式注入，**缺任一项即报错**（与 `validatePendingDecisions` 同纪律——
/// 一条会因入参缺失而恒真的断言比没有断言更坏）。
///
/// `deps`：
/// - `tracked`：**已跟踪**路径的 `Set`（来自 `readTrackedPaths`）；
/// - `sites`：站点表（默认 `TEST_REGISTRATION_SITES`）；
/// - `unreachable`：未覆盖台账（默认 `LOCALLY_UNREACHABLE`）；
/// - `readHost(host) => string | null`：读 host 文件正文（null 表示读不到）。
export function reachabilityErrors(deps = {}) {
  const { tracked, readHost } = deps;
  const sites = deps.sites ?? TEST_REGISTRATION_SITES;
  const unreachable = deps.unreachable ?? LOCALLY_UNREACHABLE;
  const errors = [];

  if (!(tracked instanceof Set)) {
    errors.push('reachability requires the tracked-path set and it was not provided');
  }
  if (typeof readHost !== 'function') {
    errors.push('reachability requires a readHost(host) function and it was not provided');
  }
  if (errors.length > 0) return errors;

  errors.push(...siteShapeErrors(sites));
  errors.push(...extensionErrors(tracked));

  const covered = new Set();
  for (const site of sites) {
    const text = readHost(site.host);
    if (text === null || text === undefined) {
      errors.push(`site ${site.id} names host ${site.host}, which is not readable in the repository`);
      continue;
    }
    // **假契约**：声明的 marker 必须**逐字**落在 host 里。
    // 「名字在表里」≠「线上真的有它」——只登记不落地的站点必须红。
    if (!String(text).includes(site.marker)) {
      errors.push(
        `site ${site.id} declares marker ${JSON.stringify(site.marker)} but host ${site.host} does not contain it verbatim — a declared site with nothing written is a lie`,
      );
      continue;
    }
    const hits = resolveSite(site, tracked);
    // **非空洞**：一个匹配不到任何**在册**文件的站点，是一条空声明。
    if (hits.length === 0) {
      errors.push(
        `site ${site.id} matches no tracked file (marker ${JSON.stringify(site.marker)}) — a site that covers nothing is a lie`,
      );
      continue;
    }
    for (const filePath of hits) covered.add(filePath);
  }

  // **闭世界**：每个在册测试文件 MUST ∈ 覆盖集 ∪ 台账。
  const ledger = new Map();
  for (const entry of unreachable) {
    if (!entry || typeof entry.path !== 'string' || typeof entry.reason !== 'string'
      || entry.reason.trim().length === 0) {
      errors.push('every unreachable-ledger entry needs a path and a non-empty reason');
      continue;
    }
    ledger.set(entry.path, entry.reason);
  }

  for (const filePath of tracked) {
    if (!isTestFile(filePath)) continue;
    if (!covered.has(filePath) && !ledger.has(filePath)) {
      errors.push(
        `test file ${filePath} is tracked but no registration site covers it and it is not in the unreachable ledger — it would never run`,
      );
    }
  }

  // **两集不相交**：一个文件名只属于一个类别。台账里的条目若**已经可达**，
  // 那它是一条**过期豁免**（台账不是垃圾桶）——必须红。
  for (const filePath of ledger.keys()) {
    if (covered.has(filePath)) {
      errors.push(
        `unreachable ledger lists ${filePath}, but a registration site already covers it — a stale exemption hides the site that now runs it`,
      );
    }
    if (!isTestFile(filePath)) {
      errors.push(
        `unreachable ledger lists ${filePath}, which is not a recognized test file — the ledger must not hold non-tests`,
      );
    } else if (!tracked.has(filePath)) {
      errors.push(
        `unreachable ledger lists ${filePath}, which is not tracked — the ledger must describe repository content`,
      );
    }
  }

  // **覆盖集非空**：与「台账为空时两集不相交退化成恒真」成对。若站点表被清空或全部解析失败，
  // 上面的闭世界会因台账为空而**全部静默通过**——这条是本轮「全不覆盖也算绿」的唯一守卫。
  if (covered.size === 0) {
    errors.push(
      'no registration site covers any tracked file — an empty coverage set makes the closed world vacuously true',
    );
  }

  return errors;
}

