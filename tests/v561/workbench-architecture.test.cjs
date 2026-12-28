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
