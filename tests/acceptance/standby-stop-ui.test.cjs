const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const Module = require('node:module');
const path = require('node:path');
const ts = require('typescript');

test('native shell keeps stage safety controls enabled while browser previews disable them', () => {
  const UI = path.resolve('apps/workbench-desktop/ui');
  const oldWindow = global.window;
  const oldTs = Module._extensions['.ts'];
  const oldTsx = Module._extensions['.tsx'];
  const oldResolve = Module._resolveFilename;
  const compile = (m, f) => m._compile(ts.transpileModule(fs.readFileSync(f, 'utf8'), { compilerOptions: { module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX, target: ts.ScriptTarget.ES2022 } }).outputText, f);
  Module._extensions['.ts'] = compile;
  Module._extensions['.tsx'] = compile;
  const React = require('react');
  const reactdir = path.dirname(require.resolve('react/package.json'));
  const reactEntry = path.join(reactdir, 'index.js');
  const serverEntry = require.resolve('react-dom/server');
  Module._resolveFilename = function (request, parent, isMain, options) {
    if (request === 'react') return reactEntry;
    if (request === 'react-dom/server') return serverEntry;
    return oldResolve.call(this, request, parent, isMain, options);
  };
  try {
    for (const native of [true, false]) {
      global.window = native ? { __TAURI__: { core: { invoke() { throw Error('render must not call models'); } } } } : {};
      for (const key of Object.keys(require.cache)) if (key.startsWith(UI + path.sep)) delete require.cache[key];
      const file = path.join(UI, 'workbench.tsx');
      const source = fs.readFileSync(file, 'utf8').replace("import './workbench.css';", '').replace(/^createRoot\(.*$/m, '');
      const m = new Module(file);
      m.filename = file;
      m.paths = Module._nodeModulePaths(path.dirname(file));
      m._compile(ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX, target: ts.ScriptTarget.ES2022 } }).outputText, file);
      const html = require('react-dom/server').renderToStaticMarkup(React.createElement(m.exports.Voice));
      const mute = html.match(/<button[^>]*aria-label="静音"[^>]*>/)?.[0];
      assert.ok(mute, 'stage mute button present');
      assert.equal(!mute.includes('disabled'), native);
      assert.match(html, /aria-label="安全控制"/);
      assert.match(html, /aria-label="开启麦克风"/);
      assert.match(html, /紧急静音|静音/);
      const topbar = html.slice(0, html.indexOf('class="body"'));
      assert.ok(!topbar.includes('安全控制'), 'top bar no longer carries the safety cluster');
      for (const label of ['>静音<', '>接管<', '>结束<']) assert.ok(!topbar.includes(label), label + ' removed from top bar');
    }
  } finally {
    global.window = oldWindow;
    Module._resolveFilename = oldResolve;
    if (oldTs) Module._extensions['.ts'] = oldTs; else delete Module._extensions['.ts'];
    if (oldTsx) Module._extensions['.tsx'] = oldTsx; else delete Module._extensions['.tsx'];
  }
});
