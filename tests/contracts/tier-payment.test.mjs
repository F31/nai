import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { readFileSync } from 'node:fs';

import { readTrackedPaths, describeFailure } from '../../scripts/contracts/git-index.mjs';
import {
  TEST_TIERS,
  TEST_REGISTRATION_SITES,
  LOCALLY_UNREACHABLE,
  declaredMarkerPaths,
  reachabilityErrors,
} from '../../scripts/contracts/test-reachability.mjs';
import { gateRegions } from '../../scripts/contracts/xtask-commands.mjs';
import { WORKFLOW_STEPS, workflowStepErrors, workflowStepsOf } from '../../scripts/contracts/workflow-steps.mjs';
import {
  HARNESS_LIB,
  CI_WORKFLOW,
  WORKBENCH_REGION,
  TIER_PAYMENTS,
  stripShellComments,
  workbenchSurface,
  tierErrors,
} from '../../scripts/contracts/tier-payment.mjs';

/// 判据的输入**全部显式注入**：本模块自己不读磁盘（遍历工作区是 W75 的 F2 根因）。
/// 真实仓库那一组在文件末尾，它读 `.git/index` 与两份真文件。
async function load() {
  const index = await readTrackedPaths('.');
  assert.ok(index.ok, describeFailure(index));

  return {
    sites: TEST_REGISTRATION_SITES,
    libText: await readFile(HARNESS_LIB, 'utf8'),
    workflowText: await readFile(CI_WORKFLOW, 'utf8'),
    tracked: index.paths,
  };
}

/// `reachabilityErrors` 要一个**同步**读盘函数。
const readHost = host => {
  try {
    return readFileSync(host, 'utf8');
  } catch {
    return null;
  }
};

/// 注入必须是**真注入**：改不到就断言失败（否则用例会假装通过）。
const patch = (text, from, to) => {
  const next = text.replace(from, to);
  assert.notEqual(next, text, `the injection must really change something: ${from}`);
  return next;
};

/* ----------------------------------------------------------------------------------------------
 * 合成世界：两个站点、一份门控宿主、一份 workflow。
 *
 * 两层的兑付面两两不同，所以一条证据不可能同时给两种签名：
 *   port   workbench → workbench_checks 区域（剥注释后）里的 marker 或 `<module>::<fn>(root`
 *   remote ci        → 某个具名 step 的 `run` 经 xtask dispatch 到达 marker 所在模块
 * -------------------------------------------------------------------------------------------- */

const LIB_STUB = [
  'fn workbench_checks(root: &Path) -> Result<(), String> {',
  '    harness::run(root, "tests/one.test.mjs")?;',
  '    Ok(())',
  '}',
  '',
  'pub fn execute(args: &[String], root: &Path) -> Result<(), String> {',
  '    match args {',
  '        ["check", "--profile", "workbench"] => { workbench_checks(root) }',
  '        ["test", "--suite", "contracts"] => { schema::contracts(root) }',
  '        _ => Ok(()),',
  '    }',
  '}',
].join('\n');

const WORKFLOW_STUB = [
  'jobs:',
  '  foundation:',
  '    steps:',
  '      - name: Workbench gate',
  '        run: cargo xtask check --profile workbench',
  '      - name: Contract suite',
  '        run: cargo xtask test --suite contracts',
].join('\n');

const fakeSites = () => [
  { id: 'port', host: HARNESS_LIB, marker: 'tests/one.test.mjs', base: '.', tier: 'workbench' },
  { id: 'remote', host: 'xtask/src/schema.rs', marker: 'tests/contracts/interop.mjs', base: '.', tier: 'ci' },
];

const fakeInputs = () => ({
  sites: fakeSites(),
  libText: LIB_STUB,
  workflowText: WORKFLOW_STUB,
});

// ---------------------------------------------------------------------------
// T1 规则闭世界
// ---------------------------------------------------------------------------

test('the payment rule table is exactly the closed set of tiers, and each tier has a site', async () => {
  assert.deepEqual(Object.keys(TIER_PAYMENTS).sort(), [...TEST_TIERS].sort());
  assert.deepEqual(TEST_TIERS, ['workbench', 'ci']);
  // **非空洞**：一个没有站点的取值让「这条规则」恒真。
  for (const tier of TEST_TIERS) {
    assert.ok(
      TEST_REGISTRATION_SITES.some(site => site.tier === tier),
      `tier ${tier} must have at least one site, or its rule is vacuously true`,
    );
  }
  assert.ok(TEST_REGISTRATION_SITES.length >= 6, 'the shipped site table must not silently shrink');
  // 两层的兑付面两两不同（一条证据不可能同时给两种签名）。
  assert.equal(new Set(Object.values(TIER_PAYMENTS).map(rule => rule.surface)).size, 2);
});

test('a tier outside the rule table is named', () => {
  const sites = [...fakeSites(), { id: 'weird', host: HARNESS_LIB, marker: 'tests/weird.test.mjs', base: '.', tier: 'nightly' }];
  const errors = tierErrors({ ...fakeInputs(), sites });
  assert.ok(
    errors.some(error => error.includes('weird') && error.includes('no payment rule')),
    `a tier with no rule must be named; got ${JSON.stringify(errors)}`,
  );
});

test('a tier value with no site is named, so its rule cannot be vacuously true', () => {
  const sites = fakeSites().filter(site => site.tier !== 'ci');
  const errors = tierErrors({ ...fakeInputs(), sites });
  assert.ok(
    errors.some(error => error.includes('no registration site declares tier "ci"')),
    `a tier with no site must be named; got ${JSON.stringify(errors)}`,
  );
});

// ---------------------------------------------------------------------------
// T2 workbench：由 workbench_checks 区域（**剥注释后**）兑付
// ---------------------------------------------------------------------------

test('a workbench marker that left the workbench region is named', () => {
  const libText = patch(LIB_STUB, '    harness::run(root, "tests/one.test.mjs")?;\n', '');
  const errors = tierErrors({ ...fakeInputs(), libText });
  assert.ok(
    errors.some(error => error.includes('port') && error.includes(`is not in the ${WORKBENCH_REGION} region`)),
    `a workbench site with no region paying for it must be named; got ${JSON.stringify(errors)}`,
  );
});

test('a marker that survives only in a comment does not pay for a tier', () => {
  const libText = patch(
    LIB_STUB,
    '    harness::run(root, "tests/one.test.mjs")?;',
    '    // harness::run(root, "tests/one.test.mjs")?;',
  );
  assert.ok(libText.includes('tests/one.test.mjs'), 'the raw harness must still contain the marker');
  const errors = tierErrors({ ...fakeInputs(), libText });
  assert.ok(
    errors.some(error => error.includes('port') && error.includes(`is not in the ${WORKBENCH_REGION} region`)),
    `a comment must not pay for a tier; got ${JSON.stringify(errors)}`,
  );
});

test('a workbench site hosted outside the harness is paid by a call to its module', () => {
  // marker 的字面量在另一个模块里，workbench 区域里出现的是 `<module>::<fn>(root`。
  // 兑付串因此由 host **派生**，不是一个可省的 `via` 字段。
  const sites = fakeSites().map(site =>
    site.id === 'port' ? { ...site, host: 'xtask/src/deps.rs' } : site,
  );

  const paid = patch(
    LIB_STUB,
    '    harness::run(root, "tests/one.test.mjs")?;',
    '    deps::check(root)?;',
  );
  assert.deepEqual(tierErrors({ ...fakeInputs(), sites, libText: paid }), [], 'a module call in the region must pay');

  const unpaid = fakeInputs().libText;
  const errors = tierErrors({ ...fakeInputs(), sites, libText: unpaid });
  assert.ok(
    errors.some(error => error.includes('port') && error.includes('deps::<fn>(root')),
    `a module that is not called in the region must be named; got ${JSON.stringify(errors)}`,
  );
});

// ---------------------------------------------------------------------------
// T4 ci：由具名 step 的 `run` → xtask dispatch → 模块兑付
// ---------------------------------------------------------------------------

test('a ci marker no step reaches through xtask dispatch is named', () => {
  const workflowText = patch(
    WORKFLOW_STUB,
    '      - name: Contract suite\n        run: cargo xtask test --suite contracts',
    '',
  );
  const errors = tierErrors({ ...fakeInputs(), workflowText });
  assert.ok(
    errors.some(error => error.includes('remote') && error.includes('reaches module "schema"')),
    `a ci-only site that no named step reaches must be named; got ${JSON.stringify(errors)}`,
  );
});

test('a workflow with no steps is named, so the ci tier cannot be vacuously true', () => {
  const workflowText = patch(
    WORKFLOW_STUB,
    [
      '      - name: Workbench gate',
      '        run: cargo xtask check --profile workbench',
      '      - name: Contract suite',
      '        run: cargo xtask test --suite contracts',
    ].join('\n'),
    '',
  );
  const errors = tierErrors({ ...fakeInputs(), workflowText });
  assert.ok(
    errors.some(error => error.includes('declares no steps')),
    `an empty workflow must be named; got ${JSON.stringify(errors)}`,
  );
});

test('the shell comment stripper drops comments and keeps commands', () => {
  assert.equal(stripShellComments('node --test a.mjs\n# tests/x.test.mjs\n'), 'node --test a.mjs\n\n');
  assert.equal(stripShellComments('node --test a.mjs # tests/x.test.mjs'), 'node --test a.mjs');
  assert.equal(stripShellComments('  # tests/x.test.mjs'), '');
  assert.ok(stripShellComments('node --test tests/x.test.mjs').includes('tests/x.test.mjs'));
});

// ---------------------------------------------------------------------------
// T5 反向：声明不得少报本机门控真正跑到的东西
// ---------------------------------------------------------------------------

test('a ci site whose marker sits in the workbench region is named', () => {
  const sites = fakeSites().map(site =>
    site.id === 'remote' ? { ...site, marker: 'tests/one.test.mjs' } : site,
  );
  const errors = tierErrors({ ...fakeInputs(), sites });
  assert.ok(
    errors.some(error => error.includes('remote') && error.includes('understates what the local gate already runs')),
    `a declaration that understates the local gate must be named; got ${JSON.stringify(errors)}`,
  );
});

// ---------------------------------------------------------------------------
// 输入完整性
// ---------------------------------------------------------------------------

test('missing inputs are named, not silently skipped', () => {
  const errors = tierErrors({ sites: fakeSites() });
  assert.ok(errors.some(error => error.includes('harness source was not provided')), JSON.stringify(errors));
  assert.ok(errors.some(error => error.includes(`${CI_WORKFLOW} was not provided`)), JSON.stringify(errors));

  const noHarness = tierErrors({ sites: fakeSites(), workflowText: WORKFLOW_STUB });
  assert.ok(noHarness.some(error => error.includes(`${HARNESS_LIB} was not provided`)), JSON.stringify(noHarness));
});

test('an empty site table names every tier instead of passing vacuously', () => {
  const errors = tierErrors({ ...fakeInputs(), sites: [] });
  assert.equal(errors.length, TEST_TIERS.length, `expected one error per tier; got ${JSON.stringify(errors)}`);
  for (const tier of TEST_TIERS) {
    assert.ok(errors.some(error => error.includes(`declares tier "${tier}"`)), JSON.stringify(errors));
  }
});

test('an unparsable harness is a named failure, not an empty verdict', () => {
  const errors = tierErrors({ ...fakeInputs(), libText: '// nothing here\n' });
  assert.ok(
    errors.some(error => error.includes('the workbench surface could not be read')),
    `an unreadable region must be named; got ${JSON.stringify(errors)}`,
  );
  assert.ok(errors.length > 0);
});

// ---------------------------------------------------------------------------
// 真实仓库
// ---------------------------------------------------------------------------

test('the real workbench region names every workbench marker once comments are stripped', async () => {
  const { libText, sites } = await load();
  const surface = workbenchSurface(libText).text;
  for (const site of sites.filter(site => site.tier === 'workbench' && site.host === HARNESS_LIB)) {
    assert.ok(surface.includes(site.marker), `the stripped workbench region must really name ${site.marker}`);
  }
  // 前提的另一半：区域本身非空且可定位。
  const region = gateRegions(libText).find(candidate => candidate.name === WORKBENCH_REGION);
  assert.ok(region, 'the harness must carry a locatable workbench_checks region');
});

test('the real repository pays for every tier declaration', async () => {
  const inputs = await load();
  const errors = tierErrors({
    sites: inputs.sites,
    libText: inputs.libText,
    workflowText: inputs.workflowText,
  });
  assert.deepEqual(errors, [], 'every shipped tier declaration must be paid for');

  // 前提的另一半：两层面都**确实**解析出了东西，否则上面的空数组可能只是「什么都没解析出来」。
  const surface = workbenchSurface(inputs.libText).text;
  for (const site of inputs.sites.filter(site => site.tier === 'workbench' && site.host === HARNESS_LIB)) {
    assert.ok(surface.includes(site.marker), `the workbench surface must really name ${site.marker}`);
  }
  assert.ok(workflowStepsOf(inputs.workflowText).length >= 10, 'the workflow step set must be non-trivial');
});

// ---------------------------------------------------------------------------
// 边界（与相邻判据互不顶替）
// ---------------------------------------------------------------------------

test('the tier judge is orthogonal to the reachability judge', async () => {
  const inputs = await load();
  const tracked = new Set([...inputs.tracked, ...declaredMarkerPaths()]);
  // 只改 `tier`，可达性一个字都不该动——`reachabilityErrors` 根本不读这个字段。
  const flipped = inputs.sites.map(site => ({ ...site, tier: site.tier === 'workbench' ? 'ci' : 'workbench' }));
  assert.deepEqual(
    reachabilityErrors({
      tracked,
      sites: flipped,
      unreachable: [...LOCALLY_UNREACHABLE],
      readHost,
    }),
    [],
    'the reachability judge must not read tier at all',
  );
  assert.ok(
    tierErrors({ ...inputs, sites: flipped }).length > 0,
    'the tier judge must be the one that notices a tier change',
  );
});

test('dropping a site reds the reachability judge but not the tier judge', async () => {
  const inputs = await load();
  const tracked = new Set([...inputs.tracked, ...declaredMarkerPaths()]);
  const dropped = inputs.sites.filter(site => site.id !== 'xtask-workbench-ci');

  assert.ok(
    reachabilityErrors({
      tracked,
      sites: dropped,
      unreachable: [...LOCALLY_UNREACHABLE],
      readHost,
    }).some(error => error.includes('tests/contracts/workbench-ci.test.mjs')),
    'W84 must notice an uncovered test file',
  );
  assert.deepEqual(
    tierErrors({ ...inputs, sites: dropped }),
    [],
    'both tiers still have sites, so the tier judge has nothing to say',
  );
});

test('renaming a CI step reds the workflow judge but not the tier judge', async () => {
  const inputs = await load();
  const renamed = patch(inputs.workflowText, 'name: Check generated contracts', 'name: Check the schema contract');
  // W95：注册的 step 身份消失 ⇒ 红。
  assert.ok(
    workflowStepErrors(CI_WORKFLOW, renamed, WORKFLOW_STEPS, new Map()).some(error => error.includes('silently disappeared')),
    'W95 must notice a registered step that vanished',
  );
  // W99：tier 只看 `run` 文本与具名 step 的存在，不看 step 名是否在册 ⇒ 仍绿。
  assert.deepEqual(tierErrors({ ...inputs, workflowText: renamed }), [], 'the tier judge must not read step names');
});
