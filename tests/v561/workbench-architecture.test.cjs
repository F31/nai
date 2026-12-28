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
  const registered = ['v561_live_status', 'v561_memory'];
  assert.deepEqual(
    g.commandSurfaceErrors({ ui: registered, registered, manifest: registered, granted: registered }),
    [],
  );
  const missingGrant = g.commandSurfaceErrors({ ui: registered, registered, manifest: registered, granted: ['v561_live_status'] });
  assert.ok(missingGrant.some(e => e.includes('v561_memory') && e.includes('未授予')), missingGrant.join('\n'));

  const uiGhost = g.commandSurfaceErrors({ ui: [...registered, 'v561_ghost'], registered, manifest: registered, granted: registered });
  assert.ok(uiGhost.some(e => e.includes('v561_ghost') && e.includes('未注册')), uiGhost.join('\n'));

  const manifestDrift = g.commandSurfaceErrors({ ui: registered, registered, manifest: [...registered, 'workbench_old'], granted: registered });
  assert.ok(manifestDrift.some(e => e.includes('workbench_old') && e.includes('多出')), manifestDrift.join('\n'));

  const grantedDrift = g.commandSurfaceErrors({ ui: registered, registered, manifest: registered, granted: [...registered, 'v561_voice_config'] });
  assert.ok(grantedDrift.some(e => e.includes('v561_voice_config') && e.includes('不存在')), grantedDrift.join('\n'));
});

test('new version-prefixed commands are rejected while the audited baseline may shrink', async () => {
  const g = await guard();
  assert.ok(g.namingErrors(['v561_live_status', 'v561_memory']).length === 0);
  const errors = g.namingErrors(['v561_live_status', 'v561_brand_new']);
  assert.equal(errors.length, 1);
  assert.match(errors[0], /v561_brand_new/);
  assert.deepEqual(g.namingErrors(['live_status', 'memory']).length, 0);
  assert.deepEqual(g.namingErrors(['v561_live_status', 'live_summary']), []);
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
});

test('retired legacy shell, UI and permission files cannot come back', async () => {
  const g = await guard();
  assert.deepEqual(g.retiredSurfaceErrors({ exists: () => false, uiRootEntries: ['night', 'v561-voice.tsx', 'v561-voice.css'] }), []);
  const returned = g.retiredSurfaceErrors({
    exists: rel => rel === 'apps/workbench-desktop/src/main.rs',
    uiRootEntries: ['night', 'v561-voice.tsx', 'v561-voice.css', 'pages.tsx'],
  });
  assert.ok(returned.some(e => e.includes('src/main.rs')), returned.join('\n'));
  assert.ok(returned.some(e => e.includes('pages.tsx')), returned.join('\n'));
});

test('frontend command literals ignore comments and collect invoke and command-field forms', async () => {
  const g = await guard();
  const found = g.collectUiCommands([{
    path: 'ui/night/x.tsx',
    text: [
      "// 注释里提到 'v561_ignored' 不算调用",
      "await native.core.invoke<State>('v561_live_status', {});",
      "const command = 'v561_memory';",
      "const row = { command: 'live_resume' };",
      "await host.core.invoke(source.command, source.payload);",
    ].join('\n'),
  }]);
  assert.deepEqual(found.sort(), ['live_resume', 'v561_live_status', 'v561_memory'].sort());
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
  const hardcoded = wired.replace('AppManifest::new().commands(manifest_commands)', 'AppManifest::new().commands(&["v561_live_status"])');
  assert.ok(g.buildManifestWiringErrors(hardcoded).some(e => e.includes('硬编码')), '硬编码清单必须被拒绝');
  assert.ok(g.buildManifestWiringErrors('AppManifest::new().commands(manifest_commands)').some(e => e.includes('未读取')), '缺少目录路径必须被拒绝');
});
