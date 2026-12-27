// V6.1 night-studio viewport and zoom qualification.
// Serves the built workbench UI to isolated headless Chrome and/or drives the
// real WebView2 workbench over CDP, measuring layout, overflow, occlusion and
// safety-control reachability at the viewport set required by P8 task 9.1.
//
// Usage:
//   node scripts/check-v561-viewports.mjs --host browser
//   node scripts/check-v561-viewports.mjs --host webview2
//   node scripts/check-v561-viewports.mjs --host both
// Options: --dist <dir> --out <dir> --exe <path> --json <path>
// WebView2 extra browser args: set NAI_V561_WEBVIEW2_EXTRA_ARGS (e.g. --no-sandbox
// in non-interactive sessions where the WebView2 sandbox stalls before navigation).
import {spawn, execFileSync} from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : fallback;
};
const host = option('--host', 'browser');
const dist = path.resolve(option('--dist', 'target-windows/v561-voice-ui'));
const out = path.resolve(option('--out', 'target-windows/tmp/v561-p8-viewports'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-v561-voice-workbench.exe'));
const jsonOut = option('--json', path.join(out, 'results.json'));

const scenarios = [
  {name: '1440x900', width: 1440, height: 900, kind: 'webview2-desktop'},
  {name: '1280x800', width: 1280, height: 800, kind: 'webview2-desktop'},
  {name: '1024x768', width: 1024, height: 768, kind: 'webview2-desktop'},
  {name: '1280x800@125%', width: 1024, height: 640, kind: 'webview2-zoom'},
  {name: '1280x800@150%', width: 853, height: 533, kind: 'webview2-zoom'},
  {name: '851x900', width: 851, height: 900, kind: 'browser-boundary'},
  {name: '850x900', width: 850, height: 900, kind: 'browser-boundary'},
  {name: '768x1024', width: 768, height: 1024, kind: 'browser'},
  {name: '390x844', width: 390, height: 844, kind: 'browser'},
];
const pages = ['live', 'settings'];

const SAFETY = /静音|接管|结束|停止/;
const measureExpression = `(() => {
  const safetyPattern = ${SAFETY};
  const vw = window.innerWidth, vh = window.innerHeight;
  const de = document.documentElement;
  const clipped = el => {
    const r = el.getBoundingClientRect();
    if (getComputedStyle(el).position === 'fixed') {
      return {left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height};
    }
    let left = r.left, top = r.top, right = r.right, bottom = r.bottom;
    for (let p = el.parentElement; p; p = p.parentElement) {
      if (p === document.body) continue;
      const ps = getComputedStyle(p);
      if (ps.overflowX !== 'visible' || ps.overflowY !== 'visible') {
        const pr = p.getBoundingClientRect();
        left = Math.max(left, pr.left); top = Math.max(top, pr.top);
        right = Math.min(right, pr.right); bottom = Math.min(bottom, pr.bottom);
      }
    }
    return {left, top, right, bottom, width: Math.max(0, right - left), height: Math.max(0, bottom - top)};
  };
  const visible = el => {
    const details = el.closest('details');
    if (details && !details.open && !el.closest('summary')) return false;
    if (el.closest('[hidden]')) return false;
    const r = clipped(el);
    const cs = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none' && cs.contentVisibility !== 'hidden';
  };
  const describe = el => (el.textContent || el.getAttribute('aria-label') || el.getAttribute('placeholder') || '').replace(/\\s+/g, ' ').trim().slice(0, 28);
  const interactive = [...document.querySelectorAll('button, a[href], input, select, textarea, summary, [role="tab"], [role="button"]')].filter(visible);
  const horizontalOffscreen = [];
  const occluded = [];
  for (const el of interactive) {
    const r = clipped(el);
    if (r.right > vw + 1 || r.left < -1) {
      horizontalOffscreen.push({tag: el.tagName.toLowerCase(), text: describe(el), left: Math.round(r.left), right: Math.round(r.right)});
      continue;
    }
    if (r.top < 0 || r.bottom > vh) continue;
    const cx = Math.min(Math.max(r.left + r.width / 2, 0), vw - 1);
    const cy = Math.min(Math.max(r.top + r.height / 2, 0), vh - 1);
    const top = document.elementFromPoint(cx, cy);
    if (top && top !== el && !el.contains(top) && !top.contains(el)) {
      occluded.push({tag: el.tagName.toLowerCase(), text: describe(el), cover: top.tagName.toLowerCase() + (top.className ? '.' + String(top.className).split(' ')[0] : '')});
    }
  }
  const buttons = [...document.querySelectorAll('button')].filter(visible).map(b => ({text: describe(b), disabled: b.disabled, inViewport: (() => { const r = clipped(b); return r.left >= -1 && r.right <= vw + 1 && r.top >= -1 && r.bottom <= vh + 1; })()}));
  const safety = buttons.filter(b => safetyPattern.test(b.text));
  const nav = document.querySelector('aside#side');
  const navStyle = nav ? getComputedStyle(nav) : null;
  const grid = document.querySelector('.nightgrid');
  const gridStyle = grid ? getComputedStyle(grid) : null;
  const settingsLayout = document.querySelector('.panel .cols');
  const settingsStyle = settingsLayout ? getComputedStyle(settingsLayout) : null;
  const columns = value => value && value !== 'none' ? value.trim().split(/\\s+/).length : 0;
  const hasBottomNav = [...document.querySelectorAll('nav, [role="navigation"]')].some(el => {
    if (!visible(el)) return false;
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return (cs.position === 'fixed' || cs.position === 'sticky') && r.bottom >= vh - 2 && r.top > vh / 2;
  });
  return {
    viewport: {width: vw, height: vh},
    doc: {clientWidth: de.clientWidth, scrollWidth: de.scrollWidth, clientHeight: de.clientHeight, scrollHeight: de.scrollHeight},
    pageHorizontalOverflow: de.scrollWidth - de.clientWidth,
    bodyHorizontalOverflow: document.body.scrollWidth - document.body.clientWidth,
    horizontalOffscreen,
    occluded,
    buttons,
    safety: safety.map(b => ({text: b.text, inViewport: b.inViewport, disabled: b.disabled})),
    navPosition: navStyle ? navStyle.position : null,
    gridColumns: gridStyle ? columns(gridStyle.gridTemplateColumns) : 0,
    gridDisplay: gridStyle ? gridStyle.display : null,
    gridHidden: grid ? !!grid.closest('[hidden]') : null,
    settingsColumns: settingsStyle ? columns(settingsStyle.gridTemplateColumns) : 0,
    hasBottomNav,
    activePage: nav ? ((nav.querySelector('.rail button.chosen') || {}).textContent || null) : null,
    title: document.title,
    level: {
      fake: document.querySelectorAll('.meter, .waves').length,
      unavailable: [...document.querySelectorAll('.levelTag')].some(el => (el.textContent || '').includes('设备电平不可用')),
    },
  };
})()`;

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const {port} = server.address();
      server.close(() => resolve(port));
    });
  });
}

const mime = {'.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.woff2': 'font/woff2'};

function serveDist(root) {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      try {
        const url = new URL(req.url, 'http://127.0.0.1');
        let rel = decodeURIComponent(url.pathname);
        if (rel === '/') rel = '/v561-voice.html';
        const file = path.resolve(root, '.' + rel);
        if (!file.startsWith(root + path.sep) && file !== root) {
          res.writeHead(403);
          res.end();
          return;
        }
        const body = fs.readFileSync(file);
        res.writeHead(200, {'Content-Type': mime[path.extname(file)] || 'application/octet-stream'});
        res.end(body);
      } catch {
        res.writeHead(404);
        res.end('not found');
      }
    });
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => resolve({server, port: server.address().port}));
  });
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener('message', event => {
      const msg = JSON.parse(event.data);
      if (msg.id && this.pending.has(msg.id)) {
        const {resolve, reject} = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
      } else if (msg.method) {
        for (const fn of this.listeners.get(msg.method) || []) fn(msg.params);
      }
    });
  }
  static async connect(wsUrl) {
    const ws = new WebSocket(wsUrl);
    await new Promise((resolve, reject) => {
      ws.addEventListener('open', resolve, {once: true});
      ws.addEventListener('error', () => reject(new Error('websocket connect failed')), {once: true});
    });
    return new Cdp(ws);
  }
  send(method, params = {}, timeoutMs = 15000) {
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) reject(new Error(`CDP timeout: ${method}`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: value => {
          clearTimeout(timer);
          resolve(value);
        },
        reject: error => {
          clearTimeout(timer);
          reject(error);
        },
      });
      this.ws.send(JSON.stringify({id, method, params}));
    });
  }
  on(method, fn) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(fn);
  }
  async evaluate(expression) {
    const result = await this.send('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true});
    if (result.exceptionDetails) throw new Error('evaluate failed: ' + (result.exceptionDetails.exception?.description || result.exceptionDetails.text));
    return result.result.value;
  }
  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

function chromeExecutable() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
  ].filter(Boolean);
  for (const candidate of candidates) if (fs.existsSync(candidate)) return candidate;
  throw new Error('No Chrome/Edge executable found; set CHROME_PATH');
}

async function browserVersion(port) {
  try {
    const response = await fetch(`http://127.0.0.1:${port}/json/version`);
    const data = await response.json();
    return data.Browser || null;
  } catch {
    return null;
  }
}

async function waitForTarget(port, accept, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  let lastError = '';
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      const targets = await response.json();
      const target = targets.find(t => t.type === 'page' && accept(t));
      if (target && target.webSocketDebuggerUrl) return target;
    } catch (error) {
      lastError = String(error?.message || error);
    }
    await sleep(300);
  }
  throw new Error('DevTools target not available: ' + lastError);
}

async function waitForLoad(cdp) {
  await new Promise(resolve => {
    const timer = setTimeout(resolve, 1500);
    cdp.on('Page.loadEventFired', () => {
      clearTimeout(timer);
      resolve();
    });
  });
  await sleep(700);
}

async function switchPage(cdp, label) {
  const clicked = await cdp.evaluate(`(() => {
    const b = [...document.querySelectorAll('button')].find(x => x.textContent.trim() === ${JSON.stringify(label)});
    if (!b) return false;
    b.click();
    return true;
  })()`);
  if (!clicked) throw new Error('page button not found: ' + label);
  await sleep(350);
}

async function captureScenario(cdp, scenario, page, results, hostLabel) {
  await cdp.send('Emulation.setDeviceMetricsOverride', {width: scenario.width, height: scenario.height, deviceScaleFactor: 1, mobile: false});
  await sleep(250);
  const metrics = await cdp.evaluate(measureExpression);
  const shot = await cdp.send('Page.captureScreenshot', {format: 'png'});
  const file = path.join(out, `${hostLabel}-${scenario.name}-${page}.png`);
  fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
  const expectations = [];
  if (page === 'live') {
    if (scenario.width >= 851) expectations.push({name: 'two-column above 850', ok: metrics.gridColumns === 2});
    else expectations.push({name: 'single-column and bottom nav at or below 850', ok: metrics.gridColumns <= 1 && metrics.hasBottomNav});
    expectations.push({name: 'live level unavailable without fake meters', ok: metrics.level.fake === 0 && metrics.level.unavailable});
  }
  if (page === 'settings') {
    if (scenario.width >= 851) expectations.push({name: 'settings two-column above 850', ok: metrics.settingsColumns === 2});
    else expectations.push({name: 'settings single-column and bottom nav at or below 850', ok: metrics.settingsColumns === 1 && metrics.hasBottomNav});
  }
  expectations.push({name: 'safety keys 静音/接管/结束 present and in viewport', ok: ['静音', '接管', '结束'].every(key => metrics.safety.some(s => s.text.includes(key) && s.inViewport))});
  const record = {host: hostLabel, scenario: scenario.name, kind: scenario.kind, page, target: {width: scenario.width, height: scenario.height}, screenshot: path.relative(process.cwd(), file), ...metrics, expectations};
  results.push(record);
  const failures = [];
  if (record.pageHorizontalOverflow > 0) failures.push(`page overflow ${record.pageHorizontalOverflow}px`);
  if (metrics.horizontalOffscreen.length) failures.push(`offscreen ${metrics.horizontalOffscreen.length}`);
  if (metrics.occluded.length) failures.push(`occluded ${metrics.occluded.length}`);
  const missed = expectations.filter(e => !e.ok).map(e => e.name);
  if (missed.length) failures.push(`spec gap: ${missed.join('; ')}`);
  console.log(`[${hostLabel}] ${scenario.name} ${page}: overflow=${record.pageHorizontalOverflow} offscreen=${metrics.horizontalOffscreen.length} occluded=${metrics.occluded.length} gridCols=${metrics.gridColumns} settingsCols=${metrics.settingsColumns} bottomNav=${metrics.hasBottomNav} safety=${metrics.safety.map(s => s.text).join('|') || '-'} ${failures.length ? 'FAIL(' + failures.join(', ') + ')' : 'ok'}`);
}

async function runOnCdp(cdp, url, hostLabel, results) {
  await cdp.send('Page.enable');
  await cdp.send('Runtime.enable');
  const exceptions = [];
  cdp.on('Runtime.exceptionThrown', params => exceptions.push(params.exceptionDetails?.text || 'exception'));
  await cdp.send('Emulation.setDeviceMetricsOverride', {width: 1440, height: 900, deviceScaleFactor: 1, mobile: false});
  if (url) {
    await cdp.send('Page.navigate', {url});
    await waitForLoad(cdp);
  } else {
    await sleep(1500);
  }
  for (const page of pages) {
    if (page === 'settings') await switchPage(cdp, '设置');
    for (const scenario of scenarios) await captureScenario(cdp, scenario, page, results, hostLabel);
    if (page === 'live') await switchPage(cdp, '场控');
  }
  console.log(`[${hostLabel}] runtime exceptions: ${exceptions.length}${exceptions.length ? ' -> ' + exceptions.slice(0, 3).join('; ') : ''}`);
  return exceptions;
}

async function runBrowser(results) {
  const {server, port: httpPort} = await serveDist(dist);
  const port = await freePort();
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'nai-v561-viewport-'));
  const child = spawn(chromeExecutable(), [
    '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
    '--disable-extensions', '--hide-scrollbars', `--user-data-dir=${profile}`,
    `--remote-debugging-port=${port}`, 'about:blank',
  ], {stdio: 'ignore'});
  try {
    const target = await waitForTarget(port, () => true, 20000);
    const version = await browserVersion(port);
    const cdp = await Cdp.connect(target.webSocketDebuggerUrl);
    try {
      const exceptions = await runOnCdp(cdp, `http://127.0.0.1:${httpPort}/v561-voice.html`, 'browser', results);
      await cdp.evaluate(`(() => {
        window.dispatchEvent(new KeyboardEvent('keydown', {key: 'm', code: 'KeyM', altKey: true, bubbles: true, cancelable: true}));
        return true;
      })()`);
      await sleep(350);
      const keyboardMute = await cdp.evaluate(`(() => {
        const alert = [...document.querySelectorAll('[role="alert"]')].find(el => {
          const text = el.textContent || '';
          return text.includes('静音') && text.includes('未收到');
        });
        return {triggered: !!alert, text: alert ? alert.textContent.trim().slice(0, 80) : null};
      })()`);
      console.log(`[browser] keyboard Alt+M unknown-receipt: ${keyboardMute.triggered ? 'ok' : 'FAIL'} ${keyboardMute.text || ''}`);
      return {host: 'browser', status: keyboardMute.triggered ? 'completed' : 'failed', browserVersion: version, exceptions, keyboardMute};
    } finally {
      cdp.close();
    }
  } catch (error) {
    console.log(`[browser] FAILED: ${error.message}`);
    return {host: 'browser', status: 'failed', error: error.message};
  } finally {
    try {
      execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], {stdio: 'ignore'});
    } catch {}
    server.close();
    try {
      fs.rmSync(profile, {recursive: true, force: true});
    } catch {}
  }
}

async function runWebView2(results) {
  if (!fs.existsSync(exe)) {
    console.log(`[webview2] FAILED: executable missing: ${exe}`);
    return {host: 'webview2', status: 'failed', error: 'executable missing'};
  }
  const port = await freePort();
  const root = path.join(out, 'webview2-localappdata');
  fs.mkdirSync(root, {recursive: true});
  // Headless/non-interactive sessions can stall the WebView2 sandbox before
  // the page navigates; callers may pass extra browser args (e.g. --no-sandbox)
  // via NAI_V561_WEBVIEW2_EXTRA_ARGS without changing the measured app.
  const extraArgs = (process.env.NAI_V561_WEBVIEW2_EXTRA_ARGS || '').trim();
  const child = spawn(exe, [], {
    stdio: 'ignore',
    env: {
      ...process.env,
      LOCALAPPDATA: root,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  let exit = null;
  child.on('exit', (code, signal) => {
    exit = {code, signal};
  });
  try {
    const target = await waitForTarget(port, t => t.type === 'page' && (t.url || '').includes('v561-voice'), 30000);
    const version = await browserVersion(port);
    const cdp = await Cdp.connect(target.webSocketDebuggerUrl);
    try {
      const url = (target.url || '').includes('v561-voice') ? target.url : null;
      const exceptions = await runOnCdp(cdp, url, 'webview2', results);
      return {host: 'webview2', status: exit ? 'failed' : 'completed', browserVersion: version, exceptions, targetUrl: target.url};
    } finally {
      cdp.close();
    }
  } catch (error) {
    console.log(`[webview2] FAILED: ${error.message}${exit ? ' (exit ' + JSON.stringify(exit) + ')' : ''}`);
    return {host: 'webview2', status: 'failed', browserVersion: await browserVersion(port), error: error.message};
  } finally {
    try {
      execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], {stdio: 'ignore'});
    } catch {}
  }
}

fs.mkdirSync(out, {recursive: true});
const results = [];
const hosts = [];
if (host === 'browser' || host === 'both') hosts.push(await runBrowser(results));
if (host === 'webview2' || host === 'both') hosts.push(await runWebView2(results));
const summary = {
  generatedAt: new Date().toISOString(),
  dist,
  exe,
  scenarios,
  hosts,
  results,
};
fs.writeFileSync(jsonOut, JSON.stringify(summary, null, 2));
console.log(`results: ${jsonOut}`);
const failed = hosts.some(h => h.status !== 'completed') || results.some(r => r.pageHorizontalOverflow > 0 || r.horizontalOffscreen.length > 0 || r.occluded.length > 0 || r.expectations.some(e => !e.ok));
process.exitCode = failed ? 1 : 0;
