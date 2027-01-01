const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const scriptUrl = pathToFileURL(path.resolve(__dirname, '../../scripts/check-workbench-architecture.mjs')).href;

async function guard() {
  return import(scriptUrl);
}

test('command surface requires UI calls to be registered, manifested and granted', async () => {
  const g = await guard();
  const registered = ['live_status', 'memory'];
  assert.deepEqual(
    g.commandSurfaceErrors({ ui: registered, registered, manifest: registered, granted: registered }),
    [],
  );
  const missingGrant = g.commandSurfaceErrors({ ui: registered, registered, manifest: registered, granted: ['live_status'] });
  assert.ok(missingGrant.some(e => e.includes('memory') && e.includes('未授予')), missingGrant.join('\n'));

  const uiGhost = g.commandSurfaceErrors({ ui: [...registered, 'v561_ghost'], registered, manifest: registered, granted: registered });
  assert.ok(uiGhost.some(e => e.includes('v561_ghost') && e.includes('未注册')), uiGhost.join('\n'));

  const manifestDrift = g.commandSurfaceErrors({ ui: registered, registered, manifest: [...registered, 'workbench_old'], granted: registered });
  assert.ok(manifestDrift.some(e => e.includes('workbench_old') && e.includes('多出')), manifestDrift.join('\n'));

  const grantedDrift = g.commandSurfaceErrors({ ui: registered, registered, manifest: registered, granted: [...registered, 'v561_voice_config'] });
  assert.ok(grantedDrift.some(e => e.includes('v561_voice_config') && e.includes('不存在')), grantedDrift.join('\n'));
});

test('stable naming rejects every version-prefixed command', async () => {
  const g = await guard();
  assert.deepEqual(g.namingErrors(['live_status', 'memory', 'trial_control']), []);
  const errors = g.namingErrors(['live_status', 'v561_live_status', 'v561_brand_new']);
  assert.equal(errors.length, 2);
  assert.match(errors[0], /v561_live_status/);
  assert.match(errors[1], /v561_brand_new/);
});

test('domain crates cannot depend on Tauri or SQLite and comments do not hide or trigger the boundary', async () => {
  const g = await guard();
  assert.deepEqual(g.parseCargoDependencyNames('[dependencies]\nnai-contracts.workspace=true\nserde = "1"\n[dev-dependencies]\ntauri = "2"\n'), ['nai-contracts', 'serde', 'tauri']);
  const clean = g.boundaryErrors({
    crate: 'crates/nai-workbench-host',
    cargoToml: '[dependencies]\nnai-contracts.workspace=true\nserde_json.workspace=true\n',
    sources: [{ path: 'crates/nai-workbench-host/src/lib.rs', text: '// tauri::Builder is not used here\npub fn ok() {}\n' }],
  });
  assert.deepEqual(clean, []);
  const dirty = g.boundaryErrors({
    crate: 'crates/nai-workbench-host',
    cargoToml: '[dependencies]\nrusqlite = "0.32"\n',
    sources: [{ path: 'crates/nai-workbench-host/src/lib.rs', text: 'pub fn bad() { let _ = tauri::Builder::default(); }\n' }],
  });
  assert.ok(dirty.some(e => e.includes('rusqlite')), dirty.join('\n'));
  assert.ok(dirty.some(e => e.includes('tauri::')), dirty.join('\n'));
  const studioClean = g.boundaryErrors({
    crate: 'crates/nai-studio',
    cargoToml: '[dependencies]\nnai-contracts.workspace=true\n',
    sources: [{ path: 'crates/nai-studio/src/lib.rs', text: 'pub mod live_director;\n' }],
  });
  assert.deepEqual(studioClean, []);
  const studioInverted = g.boundaryErrors({
    crate: 'crates/nai-studio',
    cargoToml: '[dependencies]\nnai-workbench-host={path="../nai-workbench-host"}\n',
    sources: [{ path: 'crates/nai-studio/src/trial/mod.rs', text: 'use nai_workbench_host::audition_supervisor::Controller;\n' }],
  });
  assert.ok(studioInverted.some(e => e.includes('nai-workbench-host')), studioInverted.join('\n'));
  assert.ok(studioInverted.some(e => e.includes('nai_workbench_host')), studioInverted.join('\n'));
});

test('retired legacy shell, UI and permission files cannot come back', async () => {
  const g = await guard();
  assert.deepEqual(g.retiredSurfaceErrors({ exists: () => false, uiRootEntries: ['night', 'workbench.tsx', 'workbench.css'] }), []);
  const returned = g.retiredSurfaceErrors({
    exists: rel => rel === 'apps/workbench-desktop/src/main.rs',
    uiRootEntries: ['night', 'workbench.tsx', 'workbench.css', 'pages.tsx'],
  });
  assert.ok(returned.some(e => e.includes('src/main.rs')), returned.join('\n'));
  assert.ok(returned.some(e => e.includes('pages.tsx')), returned.join('\n'));
  const adr0213 = g.retiredSurfaceErrors({
    exists: rel => rel === 'apps/output-keeper' || rel === 'apps/workbench-engine/src/bin/tts_probe.rs',
    uiRootEntries: ['night', 'workbench.tsx', 'workbench.css'],
  });
  assert.ok(adr0213.some(e => e.includes('apps/output-keeper')), adr0213.join('\n'));
  assert.ok(adr0213.some(e => e.includes('tts_probe.rs')), adr0213.join('\n'));
});

test('historical trees keep version identity while the code surface rejects v561 paths and literals', async () => {
  const g = await guard();
  const anchors = [...g.REQUIRED_ANCHORS];
  const historical = [
    'docs/reports/2026-12-29-v61-meta-gate-restart.md',
    'openspec/changes/archive/2026-12-30-v561-tts-audiocpp-backend/tasks.md',
    'tests/legacy/v311/registry.yaml',
  ];
  const cleanCode = [
    'apps/workbench-engine/src/live/control.rs',
    'tests/acceptance/registry.yaml',
  ];
  assert.deepEqual(g.codeSurfaceErrors({
    trackedPaths: [...anchors, ...historical, ...cleanCode],
    exists: rel => anchors.includes(rel),
    contents: [
      { path: 'apps/workbench-engine/src/live/control.rs', text: 'pub fn run() {}\n' },
      // 验收基线编号 ACC-V561-* 是 34 项 ACC 的稳定身份，不视为代码字面量残留
      { path: 'tests/acceptance/voice-desktop-boundary.test.cjs', text: "// ACC-V561-HEAD-01 stay baseline id\n" },
      { path: 'docs/reports/2026-12-03-v561-windows-setup.md', text: 'historical report mentions v561_live_control\n' },
    ],
  }), []);

  const errors = g.codeSurfaceErrors({
    trackedPaths: [
      ...anchors,
      ...historical,
      'apps/workbench-desktop/src/bin/v561_new.rs',
      'scripts/v561-undeclared.mjs',
    ],
    exists: rel => anchors.includes(rel) && rel !== 'tests/acceptance/registry.yaml',
    contents: [
      { path: 'apps/workbench-engine/src/live/control.rs', text: 'let x = "v561_live_control";\n' },
      { path: 'tests/acceptance/device-level-ui.test.cjs', text: 'assert.doesNotMatch(code, /v561_/);\n' },
    ],
  });
  assert.ok(errors.some(e => e.includes('v561 路径') && e.includes('v561_new.rs')), errors.join('\n'));
  assert.ok(errors.some(e => e.includes('v561 路径') && e.includes('v561-undeclared.mjs')), errors.join('\n'));
  assert.ok(errors.some(e => e.includes('v561 字面量') && e.includes('live/control.rs')), errors.join('\n'));
  assert.ok(!errors.some(e => e.includes('v561 字面量') && e.includes('device-level-ui.test.cjs')), 'negative UI fixture is exempt');
  assert.ok(errors.some(e => e.includes('必保留文件缺失') && e.includes('registry.yaml')), errors.join('\n'));
});

test('dotted legacy version self-labels are rejected outside explicit identity exceptions', async () => {
  const g = await guard();
  const anchors = [...g.REQUIRED_ANCHORS];
  const exempt = [
    'tests/acceptance/registry.yaml',
    'scripts/check-acceptance-registry.mjs',
    'scripts/start-workbench-isolated-recording.ps1',
    'tests/acceptance/obs-recording-handshake.test.ps1',
  ];
  assert.deepEqual(g.codeSurfaceErrors({
    trackedPaths: [...anchors, ...exempt],
    exists: rel => anchors.includes(rel),
    contents: [
      { path: 'tests/acceptance/registry.yaml', text: 'baseline: V5.6.1\n' },
      { path: 'scripts/check-acceptance-registry.mjs', text: "registry.baseline !== 'V5.6.1'\n" },
      { path: 'scripts/start-workbench-isolated-recording.ps1', text: "'nai V5.6.1 - local AV diagnostic'\n" },
      { path: 'tests/acceptance/obs-recording-handshake.test.ps1', text: "'nai V5.6.1 - local AV diagnostic'\n" },
    ],
  }), []);

  const errors = g.codeSurfaceErrors({
    trackedPaths: [...anchors],
    exists: rel => anchors.includes(rel),
    contents: [
      { path: 'apps/workbench-engine/src/live/control.rs', text: '//! V5.6.1 live control entrypoint.\n' },
    ],
  });
  assert.ok(errors.some(e => e.includes('v561 字面量') && e.includes('V5.6.1') && e.includes('live/control.rs')), errors.join('\n'));
});

test('frontend command collection ignores comments and ordinary string literals', async () => {
  const g = await guard();
  const found = g.collectUiCommands([{
    path: 'ui/night/x.tsx',
    text: [
      "// 注释里提到 'v561_ignored' 不算调用",
      "await native.core.invoke<State>('live_status', {});",
      "const label = 'memory';",
      "assemble('memory', 'pending', '未读取');",
      "const row = { command: 'live_resume' };",
      "await host.core.invoke(source.command, source.payload);",
    ].join('\n'),
  }], ['live_status', 'live_resume', 'memory']);
  assert.deepEqual(found.sort(), ['live_resume', 'live_status'].sort());
  const helper = g.collectUiCommands([{
    path: 'ui/night/y.tsx',
    text: "await read<Catalog>('semantic_settings'); await s.act('live_prepare');",
  }], ['semantic_settings', 'live_prepare', 'memory']);
  assert.deepEqual(helper.sort(), ['live_prepare', 'semantic_settings'].sort());
});

test('the real repository passes the workbench architecture guards', async () => {
  const g = await guard();
  const result = g.checkRepository(path.resolve(__dirname, '../..'));
  assert.deepEqual(result.errors, []);
  assert.equal(result.counts.registered, result.counts.manifest);
  assert.equal(result.counts.registered, result.counts.granted);
});

test('command catalog is the single source and rejects dangling or unregistered entries', async () => {
  const g = await guard();
  const fixed = {
    schema_version: 1,
    cargo_target: 'target',
    source: 'src.rs',
    permissions: [
      { identifier: 'allow-a', description: 'A', manual: true },
      { identifier: 'allow-b', description: 'B', manual: false },
    ],
    commands: [
      { name: 'a', domain: 'd', permission: 'allow-a', ui: [] },
      { name: 'b', domain: 'd', permission: 'allow-b', ui: ['ui/x.tsx'] },
    ],
  };
  assert.deepEqual(g.commandCatalogErrors({
    catalog: fixed, registered: ['a', 'b'], granted: ['a', 'b'], ui: ['b'],
  }), []);

  const mismatch = {
    ...fixed,
    permissions: [
      { identifier: 'allow-a', description: 'A', manual: true },
      { identifier: 'allow-other', description: 'B', manual: false },
    ],
    commands: [
      { name: 'a', domain: 'd', permission: 'allow-a', ui: [] },
      { name: 'b', domain: 'd', permission: 'allow-other', ui: ['ui/x.tsx'] },
    ],
  };
  assert.ok(g.validateCatalog(mismatch).some(e => e.includes('allow-other')), '自动权限标识符须等于 allow-<命令>');

  const dup = { ...fixed, commands: [...fixed.commands, fixed.commands[0]] };
  assert.ok(g.validateCatalog(dup).some(e => e.includes('命令重复')));
  const dangling = { ...fixed, commands: fixed.commands.map(c => ({ ...c, permission: 'allow-missing' })) };
  assert.ok(g.validateCatalog(dangling).some(e => e.includes('未定义权限')));
  const emptyManual = {
    ...fixed,
    permissions: [...fixed.permissions, { identifier: 'allow-empty', description: 'E', manual: true }],
  };
  assert.ok(g.validateCatalog(emptyManual).some(e => e.includes('没有任何命令')));

  const drift = g.commandCatalogErrors({
    catalog: fixed,
    registered: ['a', 'b', 'ghost'],
    granted: ['a'],
    ui: ['b', 'ui_ghost'],
  });
  assert.ok(drift.some(e => e.includes('未登记的') && e.includes('ghost')), drift.join('\n'));
  assert.ok(drift.some(e => e.includes('未获权限授予') && e.includes('b')), drift.join('\n'));
  assert.ok(drift.some(e => e.includes('目录外命令') && e.includes('ui_ghost')), drift.join('\n'));
});

test('catalog ui entries must match the files that actually call each command', async () => {
  const g = await guard();
  const catalog = { commands: [
    { name: 'a', ui: ['ui/one.tsx'] },
    { name: 'b', ui: [] },
  ] };
  assert.deepEqual(g.uiDeclarationErrors({ catalog, uiByCommand: { a: ['ui/one.tsx'] } }), []);
  const errors = g.uiDeclarationErrors({ catalog, uiByCommand: { a: ['ui/one.tsx', 'ui/two.tsx'], b: ['ui/one.tsx'] } });
  assert.ok(errors.some(e => e.includes('a') && e.includes('ui/two.tsx')), errors.join('\n'));
  assert.ok(errors.some(e => e.includes('b') && e.includes('ui/one.tsx')), errors.join('\n'));
});

test('permissions toml is rendered from the catalog and detects drift', async () => {
  const g = await guard();
  const commands = await import(pathToFileURL(path.resolve(__dirname, '../../scripts/workbench-commands.mjs')).href);
  const catalog = {
    schema_version: 1,
    cargo_target: 'target',
    source: 'src.rs',
    permissions: [
      { identifier: 'allow-a', description: 'A', manual: true },
      { identifier: 'allow-b', description: 'B', manual: false },
    ],
    commands: [
      { name: 'alpha', domain: 'd', permission: 'allow-a', ui: [] },
      { name: 'beta', domain: 'd', permission: 'allow-a', ui: [] },
      { name: 'allow-b', domain: 'd', permission: 'allow-b', ui: [] },
    ],
  };
  const toml = commands.renderPermissionsToml(catalog);
  assert.match(toml, /identifier = "allow-a"/);
  assert.match(toml, /commands\.allow = \["alpha", "beta"\]/);
  assert.ok(!toml.includes('allow-b'), '自动权限不得写入手工权限文件');
  const repo = path.resolve(__dirname, '../..');
  assert.deepEqual(commands.permissionsDrift(repo, commands.loadCatalog(repo)), []);
});

test('build.rs manifest is wired to the command catalog instead of a hardcoded list', async () => {
  const g = await guard();
  const wired = [
    'println!("cargo:rerun-if-changed=../../schemas/workbench/commands.json");',
    'let catalog_path = root.join("../../schemas/workbench/commands.json");',
    'AppManifest::new().commands(manifest_commands)',
  ].join('\n');
  assert.deepEqual(g.buildManifestWiringErrors(wired), []);
  const hardcoded = wired.replace('AppManifest::new().commands(manifest_commands)', 'AppManifest::new().commands(&["live_status"])');
  assert.ok(g.buildManifestWiringErrors(hardcoded).some(e => e.includes('硬编码')), '硬编码清单必须被拒绝');
  assert.ok(g.buildManifestWiringErrors('AppManifest::new().commands(manifest_commands)').some(e => e.includes('未读取')), '缺少目录路径必须被拒绝');
});

test('real-host scripts follow the current harness waitForTarget signature', async () => {
  const g = await guard();
  assert.deepEqual(g.harnessCallErrors([
    { path: 'scripts/check-ok.mjs', text: "const target = await waitForTarget(debugPort, t => (t.url || '').includes('workbench'), 40000);\n" },
  ]), []);
  const stale = g.harnessCallErrors([
    { path: 'scripts/check-stale.mjs', text: '  const target = await waitForTarget(debugPort, 40000);\n' },
  ]);
  assert.equal(stale.length, 1);
  assert.match(stale[0], /check-stale\.mjs:1/);
  assert.equal(g.harnessCallErrors([
    { path: 'scripts/check-commented.mjs', text: '// waitForTarget(debugPort, 40000) in a comment\n' },
  ]).length, 0);
  assert.equal(g.harnessCallErrors([
    { path: 'scripts/check-multiline.mjs', text: 'waitForTarget(\n  port,\n  accept,\n  30000,\n);\n' },
  ]).length, 0);
});

test('api.ts COMMANDS constant mirrors the command catalog exactly', async () => {
  const g = await guard();
  const catalog = { commands: [
    { name: 'live_status', domain: 'live', permission: 'allow-voice-control', ui: [] },
    { name: 'memory', domain: 'memory', permission: 'allow-voice-control', ui: [] },
  ] };
  const source = 'export const COMMANDS = {\n  live_status: \'live_status\',\n  memory: \'memory\',\n} as const;';
  assert.deepEqual(g.apiCommandErrors(source, catalog), []);
  const missing = g.apiCommandErrors(source.replace("  memory: 'memory',\n", ''), catalog);
  assert.ok(missing.some(e => e.includes('缺少 memory')), missing.join('\n'));
  const extra = g.apiCommandErrors(source.replace("} as const;", "  ghost: 'ghost',\n} as const;"), catalog);
  assert.ok(extra.some(e => e.includes('多出目录外命令 ghost')), extra.join('\n'));
});

test('unsafe is confined to the shared-memory leaf adapter', async () => {
  const g = await guard();
  assert.deepEqual(g.unsafeErrors([
    { path: 'adapters/shared-memory/src/lib.rs', text: 'pub fn read() { unsafe { core::ptr::null::<u8>(); } }' },
    { path: 'apps/workbench-engine/src/a.rs', text: '// unsafe is only a comment\nfn ok() -> &\'static str { "unsafe" }\n/* /* nested */ unsafe */\n' },
  ]), []);
  const keyword = g.unsafeErrors([
    { path: 'apps/workbench-engine/src/a.rs', text: 'fn f() { unsafe { core::ptr::null::<u8>(); } }' },
  ]);
  assert.equal(keyword.length, 1);
  assert.match(keyword[0], /apps\/workbench-engine\/src\/a\.rs/);
  assert.match(keyword[0], /adapters\/shared-memory\//);
  const lint = g.unsafeErrors([
    { path: 'crates/nai-studio/src/lib.rs', text: '#![allow(unsafe_code)]\npub fn ok() {}\n' },
  ]);
  assert.ok(lint.some(e => e.includes('unsafe_code')), lint.join('\n'));
  const manifest = g.unsafeManifestErrors([
    { path: 'adapters/shared-memory/Cargo.toml', text: '[lints.clippy]\nall="warn"\n' },
    { path: 'crates/nai-studio/Cargo.toml', text: '[lints]\nworkspace=false\n[lints.rust]\nunsafe_code="allow"\n' },
  ]);
  assert.equal(manifest.length, 2, manifest.join('\n'));
  assert.deepEqual(g.unsafeErrors([
    { path: 'adapters/shared-memory/src/lib.rs', text: 'unsafe { }' },
  ]), []);
});

test('production engine and desktop code cannot name an interpreter', async () => {
  const g = await guard();
  assert.deepEqual(g.interpreterErrors([
    { path: 'apps/workbench-engine/src/ok.rs', text: [
      'fn configure(cmd: &mut std::process::Command, path: &std::path::Path) {',
      '    cmd.env("PYTHONPATH", path).env("PYTHONUTF8", "1");',
      '    // "python.exe" in a comment is not a code reference',
      '}',
      '#[cfg(test)]',
      'mod tests {',
      '    use super::*;',
      '    #[test]',
      '    fn fixture() { let _ = std::process::Command::new("python"); let _ = "x.py"; }',
      '}',
    ].join('\n') },
    { path: 'apps/workbench-desktop/src/ok.rs', text: 'const CONTRACTS: &str = "packages/contracts-python/src/generated";' },
    { path: 'crates/nai-contracts/src/ok.rs', text: 'pub const ENV: &str = "NAI_AVATAR_PYTHON";' },
  ]), []);
  const named = g.interpreterErrors([
    { path: 'apps/workbench-engine/src/bad.rs', text: 'fn f() { let _ = std::process::Command::new("python.exe"); }' },
  ]);
  assert.equal(named.length, 1, named.join('\n'));
  assert.match(named[0], /bad\.rs/);
  assert.match(named[0], /python\.exe/);
  const literal = g.interpreterErrors([
    { path: 'apps/workbench-desktop/src/bad.rs', text: 'const WORKER: &str = "scripts/flashhead_stream_worker.py";' },
  ]);
  assert.ok(literal.some(e => e.includes('.py')), literal.join('\n'));
  const testOnly = g.interpreterErrors([
    { path: 'crates/nai-studio/src/bad.rs', text: 'pub fn ok() {}\n#[cfg(test)]\nmod tests {\n    fn t() { let _ = "python3"; }\n}\n' },
  ]);
  assert.deepEqual(testOnly, []);
  // 原始字符串与字符字面量不得让掩码错位（掩码后仍能识别 `#[cfg(test)]` 边界）。
  const raw = g.interpreterErrors([
    { path: 'crates/nai-workbench-host/src/raw.rs', text: 'const S: &str = r#"python"#;\n#[cfg(test)]\nmod tests { fn t() { let _ = "python.exe"; } }\n' },
  ]);
  assert.equal(raw.length, 1, raw.join('\n'));
  assert.match(raw[0], /raw\.rs/);
});

test('composer crate may not touch Tauri, rusqlite or the desktop shell', async () => {
  const g = await guard();
  const clean = g.boundaryErrors({
    crate: 'crates/nai-composer',
    cargoToml: '[dependencies]\nnai-studio.workspace=true\nnai-contracts.workspace=true\nserde.workspace=true\n',
    sources: [{ path: 'crates/nai-composer/src/lib.rs', text: 'pub mod reply;\n// tauri::Builder in prose is fine\n' }],
  });
  assert.deepEqual(clean, []);
  const dirty = g.boundaryErrors({
    crate: 'crates/nai-composer',
    cargoToml: '[dependencies]\ntauri = "2"\nrusqlite = "0.40"\n',
    sources: [{ path: 'crates/nai-composer/src/lib.rs', text: 'pub fn bad() { let _ = tauri::Builder::default(); }\n' }],
  });
  assert.ok(dirty.some(e => e.includes('不得依赖 tauri')), dirty.join('\n'));
  assert.ok(dirty.some(e => e.includes('不得依赖 rusqlite')), dirty.join('\n'));
  assert.ok(dirty.some(e => e.includes('tauri::')), dirty.join('\n'));
});

test('desktop shell may not touch adapter crates outside the shrinking exception list', async () => {
  const g = await guard();
  const clean = g.desktopAdapterErrors({
    sources: [{ path: 'apps/workbench-desktop/src/bin/commands/greeting.rs', text: '// nai_llm_openai in prose is fine\nlet _ = 1;\n' }],
  });
  assert.deepEqual(clean, []);
  const dirty = g.desktopAdapterErrors({
    sources: [
      { path: 'apps/workbench-desktop/src/bin/new_module.rs', text: 'use nai_llm_openai::run;\n' },
      { path: 'apps/workbench-desktop/src/bin/other.rs', text: 'let x: nai_audio_cpal::recorder::Recorder;\n' },
      { path: 'apps/workbench-desktop/src/bin/hidden.rs', text: '// nai_foundation_sqlite in a comment only\n' },
    ],
  });
  assert.ok(dirty.some(e => e.includes('bin/new_module.rs') && e.includes('nai_llm_openai')), dirty.join('\n'));
  assert.ok(dirty.some(e => e.includes('bin/other.rs') && e.includes('nai_audio_cpal')), dirty.join('\n'));
  assert.equal(dirty.filter(e => e.includes('hidden.rs')).length, 0);
});

test('desktop adapter exception inventory is empty after the S2 sweep and stays frozen', async () => {
  const g = await guard();
  // S2 收口冻结点：例外清单已清空（runtime/setup/tts_settings/faq/semantic/voice_library/chat/faq_catalog/video_library/visual_settings/workbench 全部随 host 门面摘除），恢复例外必须显式改守卫并说明理由。
  assert.equal(g.DESKTOP_ADAPTER_EXCEPTIONS.length, 0);
  assert.equal(g.DESKTOP_FORBIDDEN_ADAPTER_CODE.length, 5);
  const dirty = g.desktopAdapterErrors({
    sources: [
      { path: 'apps/workbench-desktop/src/bin/new_module.rs', text: 'use nai_foundation_sqlite::workbench_store::DataRoot;\n' },
      { path: 'apps/workbench-desktop/src/bin/other.rs', text: 'let x: nai_llm_openai::LlmWorkerResult;\n' },
    ],
  });
  assert.ok(dirty.some(e => e.includes('bin/new_module.rs') && e.includes('nai_foundation_sqlite')), dirty.join('\n'));
  assert.ok(dirty.some(e => e.includes('bin/other.rs') && e.includes('nai_llm_openai')), dirty.join('\n'));
});

test('the real desktop shell violates only inside the frozen exception inventory', async () => {
  const g = await guard();
  const { execFileSync } = require('node:child_process');
  const root = path.resolve(__dirname, '../..');
  const tracked = execFileSync('git', ['-C', root, 'ls-files', 'apps/workbench-desktop/src'], { encoding: 'utf8' })
    .split('\n').filter(file => file.endsWith('.rs'))
    .map(file => ({ path: file, text: require('node:fs').readFileSync(path.join(root, file), 'utf8') }));
  const errors = g.desktopAdapterErrors({ sources: tracked });
  assert.deepEqual(errors, []);
});
