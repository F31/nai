/// 站点**图层声明（`tier`）的兑付**闭世界。
///
/// `TEST_REGISTRATION_SITES` 的每个站点都声明了一个 `tier`，意思是「**跑它的最低一层门控**」：
/// `workbench` = `xtask/src/lib.rs::workbench_checks`（原 `portable`/`full` 两档已并入本机工作台门控）、
/// `ci` = 只在 CI 工作流里经 xtask dispatch 跑（`test --suite contracts` → `schema::contracts`）。
///
/// 这个模块存在的理由：`tier` 此前**只有形状检查**（`siteShapeErrors` 里的
/// `TEST_TIERS.includes(site.tier)`）——一个站点把 `tier` 从 `portable` 改成 `full`
/// 不会改变覆盖集、不会改变闭世界、门控照样全绿。**声明没有付代价**。
///
/// 于是补法与母题同形：**声明的兑付平面由宿主解析得出**，MUST NOT 是站点自己那段文本。
/// 三条纪律照抄自前轮：
/// 1. **判定域由解析得出**（W96）：`gateRegions` / `workflowStepsOf` / `suiteArmBody`，
///    不是一个全文 `.includes()`——marker 可填自己的文本 ⇒ 自我满足。
/// 2. **注释不是引用**：`workbench_checks` 区域的**原文**可能含某站点的 marker 但只在注释里 ⇒
///    不剥注释，`ci` 站点会被注释自我满足。
/// 3. **对称方向也要堵**（W96「逃离」教训）：只做正向会漏掉「声明少报了本机门控真正跑到的东西」
///    ⇒ `ci` 的 marker MUST NOT 落在 workbench 区域里。

import {TEST_TIERS, TEST_REGISTRATION_SITES} from './test-reachability.mjs';
import {gateRegions} from './xtask-commands.mjs';
import {stripRustComments, suiteArmBody, ciXtaskCommands} from './gate-coverage.mjs';
import {workflowStepsOf} from './workflow-steps.mjs';

/// 门控宿主：`workbench` 面的**唯一**来源。
export const HARNESS_LIB = 'xtask/src/lib.rs';

/// CI 工作流：`ci` 面的**唯一**来源。
export const CI_WORKFLOW = '.github/workflows/foundation.yml';

/// `workbench` 区域的名字（`gateRegions` 对 `fn workbench_checks(` 的函数体使用的名字）。
export const WORKBENCH_REGION = 'workbench_checks';

/// **兑付规则表**：每个 tier 取值 ⇒ 兑付它的那一层**面**。
///
/// 这是一张**闭集**：它的键集 MUST 等于 `TEST_TIERS`。新增一个 tier 取值而不在这里归类，
/// 会让判据**静默地不认识它**（取值域闭世界只写「运行时域外 ⇒ 失败」是不够的，那道
/// 只能挡住**已有的**取值）。`tierErrors` 的第一条断言就是这两张表的键集相等。
export const TIER_PAYMENTS = {
  workbench: {surface: 'workbench_checks-region'},
  ci: {surface: 'ci-dispatch-call'},
};

/// 从 host 路径取模块名（`xtask/src/schema.rs` ⇒ `schema`）。
function moduleStem(host) {
  return String(host).replace(/^.*\//, '').replace(/\.rs$/, '');
}

/// 剥掉 shell / `run:` 块里的注释：整行注释（`^\s*#`）与尾注（前导空白 + `#` 到行尾）。
///
/// **为什么必须有这一层**：`run:` 里写一行 `# tests/x.test.mjs` 是**散文**，它不执行任何东西；
/// 不剥注释就会把「没有人跑它」换成「有人提到它」。
///
/// ⚠️ 有意**单向保守**：引号内的 ` #` 也会被当成注释起点（当前仓库没有任何命令含它）。
/// 过剥的代价是**假红**（该付的代价看不见），方向安全；反之（不剥）的代价是**假绿**。
export function stripShellComments(text) {
  return String(text)
    .split('\n')
    .map(line => {
      const cut = line.replace(/\s+#.*$/, '');
      return /^\s*#/.test(cut) ? '' : cut;
    })
    .join('\n');
}

/// `workbench` 兑付面：`gateRegions(libText)` 的 `workbench_checks` 区域，**再剥注释**。
/// 不可定位 / 不可解析 ⇒ 抛（调用方转成一条具名错误，MUST NOT 静默返回空错误数组）。
export function workbenchSurface(libText) {
  if (typeof libText !== 'string' || libText === '') {
    throw new Error('the harness source was not provided, so no workbench tier can be judged');
  }
  const regions = gateRegions(libText);
  const region = regions.find(candidate => candidate.name === WORKBENCH_REGION);
  if (!region) {
    throw new Error(`the harness carries no \`${WORKBENCH_REGION}\` region`);
  }
  return {text: stripRustComments(region.text)};
}

/// 一个 `workbench` 站点的兑付串。**形状由 host 派生**，不留可选的 `via` 字段
/// （「可选」就是判据的缝——一个可省的字段会让某个站点悄悄走默认分支）。
///
/// - host 是宿主文件本身 ⇒ 兑付串就是 marker（内联注册：`--test <marker>` 就写在区域里）；
/// - 否则 ⇒ 兑付串是「该 host 的模块在区域里被调用」，形状收紧到 `<module>::<fn>(root`
///   （`root` 是本仓库这些入口的统一实参约定：`deps::check(root)`、`schema::node(root, …)`）。
function workbenchPayment(site, surface) {
  const where = `the ${WORKBENCH_REGION} region of ${HARNESS_LIB}`;
  if (site.host === HARNESS_LIB) {
    return {token: site.marker, ok: surface.text.includes(site.marker), where};
  }
  const stem = moduleStem(site.host).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const call = new RegExp(`\\b${stem}::\\w+\\(root`);
  return {token: `${stem}::<fn>(root`, ok: call.test(surface.text), where};
}

/// **对称方向**：`ci` 站点的 marker MUST NOT 落在 workbench 区域（剥注释后）里。
/// 否则该声明**少报**了本机门控真正跑到的东西 ⇒「逃离 workbench 面」成了一条合法路径
/// （`tier` 的语义是「跑它的**最低**一层」，所以「也在 workbench 面里」意味着它就该声明 `workbench`）。
function reverseErrors(sites, surface) {
  const errors = [];
  for (const site of sites) {
    if (site.tier === 'workbench') continue;
    if (surface.text.includes(site.marker)) {
      errors.push(
        `site ${site.id} declares tier ${site.tier} yet its marker ${JSON.stringify(site.marker)} is inside ${WORKBENCH_REGION} of ${HARNESS_LIB} once comments are stripped — the declaration understates what the local gate already runs`,
      );
    }
  }
  return errors;
}

/// 一条 CI xtask 命令**经 dispatch 到达的模块名集合**。
///
/// - `test --suite X`：dispatch arm 的体（`schema::contracts(root)`）里被调用的模块；
///   找不到 arm ⇒ 返回 `null`（那是覆盖/命令面判据的对象，本判据不重复报）。
/// - `check --profile workbench`：`workbench_checks` 区域里被调用的模块；
/// - 其他命令：本判据不解释（返回空集）——它们若承担站点兑付，下面的「没人兑付」会具名。
function modulesReachedBy(command, libText) {
  const suite = /^test --suite ([A-Za-z0-9_-]+)$/.exec(command);
  if (suite !== null) {
    let body;
    try {
      body = suiteArmBody(libText, suite[1]);
    } catch {
      return new Set();
    }
    return new Set([...body.matchAll(/\b([a-z_][a-z0-9_]*)::\w+\s*\(/g)].map(match => match[1]));
  }
  if (command === 'check --profile workbench') {
    let region;
    try {
      region = gateRegions(libText).find(candidate => candidate.name === WORKBENCH_REGION);
    } catch {
      return new Set();
    }
    if (!region) return new Set();
    return new Set([...region.text.matchAll(/\b([a-z_][a-z0-9_]*)::\w+\s*\(/g)].map(match => match[1]));
  }
  return new Set();
}

/// `ci` 的兑付：marker 所在的模块 MUST 被某个**具名** CI step 的 xtask 命令经 dispatch 到达。
///
/// 「具名」= `workflowStepsOf` 给出的 `identity !== ''`（W95 的身份定义）：一条没有名字的 `run`
/// 无法被指向，也就不该成为证据。
function ciPayments(sites, workflowText, libText) {
  let steps;
  try {
    steps = workflowStepsOf(workflowText);
  } catch (error) {
    return [`${CI_WORKFLOW} could not be parsed, so no ci tier can be judged: ${error.message}`];
  }
  const errors = [];
  if (steps.length === 0) {
    errors.push(`${CI_WORKFLOW} declares no steps — an empty step set makes the ci tier vacuously true`);
  }
  const named = steps.filter(step => step.identity !== '');
  const reached = new Set();
  for (const step of named) {
    for (const command of ciXtaskCommands(stripShellComments(step.run))) {
      for (const stem of modulesReachedBy(command, libText)) reached.add(stem);
    }
  }
  for (const site of sites) {
    const stem = moduleStem(site.host);
    if (!reached.has(stem)) {
      errors.push(
        `site ${site.id} declares tier ci yet no named step's run in ${CI_WORKFLOW} reaches module ${JSON.stringify(stem)} through xtask dispatch — a CI-only site that no named step runs is silently unreachable`,
      );
    }
  }
  return errors;
}

/// 主判据。入参**显式注入**；缺输入按其**需要**具名（MUST NOT 静默跳过——
/// 一条会因入参缺失而恒真的断言比没有断言更坏）。
///
/// - `sites`：站点表（默认 `TEST_REGISTRATION_SITES`）；
/// - `libText`：`xtask/src/lib.rs` 全文（`workbench` 的兑付面、`ci` 的 dispatch 链，以及
///   `ci` 的反向断言都靠它）；
/// - `workflowText`：`.github/workflows/foundation.yml` 全文（存在 `ci` 站点时必需）。
export function tierErrors({sites = TEST_REGISTRATION_SITES, libText, workflowText} = {}) {
  const errors = [];

  // ---------- T1 规则闭世界：取值域的两道 ----------
  const declared = [...TEST_TIERS].sort();
  const ruled = Object.keys(TIER_PAYMENTS).sort();
  if (declared.join('|') !== ruled.join('|')) {
    errors.push(
      `TEST_TIERS (${declared.join(', ')}) and TIER_PAYMENTS (${ruled.join(', ')}) disagree — a tier with no payment rule would be silently unrecognised`,
    );
  }

  const list = [...sites];
  for (const site of list) {
    if (!Object.prototype.hasOwnProperty.call(TIER_PAYMENTS, site.tier)) {
      errors.push(
        `site ${site.id} declares tier ${JSON.stringify(site.tier)}, which has no payment rule — a tier outside the rule table is a label, not a declaration`,
      );
    }
  }
  for (const tier of TEST_TIERS) {
    if (!list.some(site => site.tier === tier)) {
      errors.push(
        `no registration site declares tier ${JSON.stringify(tier)} — a payment rule with no site to pay for is vacuously true`,
      );
    }
  }

  const ofTier = tier => list.filter(site => site.tier === tier);

  // ---------- T2 + T5：workbench 面的正向与反向 ----------
  if (list.length > 0) {
    let surface = null;
    try {
      surface = workbenchSurface(libText);
    } catch (error) {
      errors.push(`the workbench surface could not be read, so no tier can be judged against it: ${error.message}`);
    }
    if (surface !== null) {
      for (const site of ofTier('workbench')) {
        const payment = workbenchPayment(site, surface);
        if (!payment.ok) {
          errors.push(
            `site ${site.id} declares tier workbench yet ${JSON.stringify(payment.token)} is not in ${payment.where} — a tier declaration with no region paying for it is a lie`,
          );
        }
      }
      errors.push(...reverseErrors(list, surface));
    }
  }

  // ---------- T4：ci 面（具名 step 的 run → xtask dispatch → 模块） ----------
  const ci = ofTier('ci');
  if (ci.length > 0) {
    if (typeof workflowText !== 'string' || workflowText === '') {
      errors.push(
        `tier ci is declared by ${ci.length} site(s) but ${CI_WORKFLOW} was not provided, so nothing can be judged`,
      );
    } else if (typeof libText !== 'string' || libText === '') {
      errors.push(
        `tier ci is declared by ${ci.length} site(s) but ${HARNESS_LIB} was not provided, so nothing can be judged`,
      );
    } else {
      errors.push(...ciPayments(ci, workflowText, libText));
    }
  }

  return errors;
}
