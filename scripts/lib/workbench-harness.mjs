// Shared harness for the workbench walkthrough, viewport and real-host scripts.
// Keeps browser/WebView2 launch, CDP transport, static serving and shell waits
// in one place; each caller keeps its own assertions and evidence output.
import {spawn, execFileSync} from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';

const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.svg': 'image/svg+xml',
  '.png': 'image/png', '.jpg': 'image/jpeg', '.woff2': 'font/woff2',
};

export const option = (name, fallback, args = process.argv.slice(2)) => {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : fallback;
};

export const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

export function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const {port} = server.address();
      server.close(() => resolve(port));
    });
  });
}

export function serveDist(dir) {
  const root = path.resolve(dir);
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      try {
        const url = new URL(req.url, 'http://127.0.0.1');
        let rel = decodeURIComponent(url.pathname);
        if (rel === '/') rel = '/workbench.html';
        const file = path.resolve(root, '.' + rel);
        if (!file.startsWith(root + path.sep) && file !== root) {
          res.writeHead(403);
          res.end();
          return;
        }
        const body = fs.readFileSync(file);
        res.writeHead(200, {'Content-Type': MIME[path.extname(file)] || 'application/octet-stream'});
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

export class Cdp {
  constructor(ws, timeoutMs = 15000) {
    this.ws = ws;
    this.timeoutMs = timeoutMs;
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
  static async connect(wsUrl, timeoutMs = 15000) {
    const ws = new WebSocket(wsUrl);
    await new Promise((resolve, reject) => {
      ws.addEventListener('open', resolve, {once: true});
      ws.addEventListener('error', () => reject(new Error('websocket connect failed')), {once: true});
    });
    return new Cdp(ws, timeoutMs);
  }
  send(method, params = {}, timeoutMs = this.timeoutMs) {
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) reject(new Error(`CDP timeout: ${method}`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: value => { clearTimeout(timer); resolve(value); },
        reject: error => { clearTimeout(timer); reject(error); },
      });
      this.ws.send(JSON.stringify({id, method, params}));
    });
  }
  on(method, fn) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(fn);
  }
  async evaluate(expression, timeoutMs = this.timeoutMs) {
    const result = await this.send('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true}, timeoutMs);
    if (result.exceptionDetails) throw new Error('evaluate failed: ' + (result.exceptionDetails.exception?.description || result.exceptionDetails.text));
    return result.result.value;
  }
  close() {
    try { this.ws.close(); } catch {}
  }
}

export function chromeExecutable() {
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

export async function browserVersion(port) {
  try {
    const response = await fetch(`http://127.0.0.1:${port}/json/version`);
    const data = await response.json();
    return data.Browser || null;
  } catch {
    return null;
  }
}

export async function waitForTarget(port, accept, timeoutMs, pollMs = 300) {
  if (typeof accept !== 'function') {
    throw new TypeError('waitForTarget expects (port, accept, timeoutMs): accept must be a function');
  }
  if (!Number.isFinite(timeoutMs)) {
    throw new TypeError('waitForTarget expects (port, accept, timeoutMs): timeoutMs must be a finite number');
  }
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
    await sleep(pollMs);
  }
  throw new Error('DevTools target not available: ' + lastError);
}

export async function waitForShell(cdp, timeoutMs, readyExpression = `!!document.querySelector('#side .rail')`) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if (await cdp.evaluate(readyExpression)) return;
    } catch {}
    await sleep(250);
  }
  throw new Error('night shell did not render');
}

export async function clickButton(cdp, scope, text) {
  const clicked = await cdp.evaluate(`(() => {
    const root = document.querySelector(${JSON.stringify(scope)});
    if (!root) return false;
    const b = [...root.querySelectorAll('button')].find(x => x.textContent.trim() === ${JSON.stringify(text)} || (x.getAttribute('aria-label') || '') === ${JSON.stringify(text)});
    if (!b) return false;
    b.click();
    return true;
  })()`);
  if (!clicked) throw new Error(`button not found: ${scope} > ${text}`);
}

export async function clickTab(cdp, label) {
  const clicked = await cdp.evaluate(`(() => {
    const b = [...document.querySelectorAll('[role="tab"]')].find(x => x.textContent.trim() === ${JSON.stringify(label)});
    if (!b) return false;
    b.click();
    return true;
  })()`);
  if (!clicked) throw new Error(`tab not found: ${label}`);
}

export function killTree(pid) {
  try {
    execFileSync('taskkill', ['/PID', String(pid), '/T', '/F'], {stdio: 'ignore'});
  } catch {}
}

export async function launchBrowser({prefix = 'nai-browser-', width, height}) {
  const port = await freePort();
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  const args = [
    '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
    '--disable-extensions', '--hide-scrollbars', `--user-data-dir=${profile}`,
    `--remote-debugging-port=${port}`, 'about:blank',
  ];
  if (width) args.splice(0, 0, `--window-size=${width},${height}`);
  const child = spawn(chromeExecutable(), args, {stdio: 'ignore'});
  return {port, profile, child};
}

/** Launch the real Tauri workbench exe with an isolated LOCALAPPDATA and data root. */
export function launchWebView2({exe, prefix = 'nai-wv-', args = [], env = {}, profile, dataRoot}) {
  const portPromise = freePort();
  const workProfile = profile || fs.mkdtempSync(path.join(os.tmpdir(), prefix + 'profile-'));
  const workData = dataRoot === undefined ? fs.mkdtempSync(path.join(os.tmpdir(), prefix + 'data-')) : dataRoot;
  const exeArgs = args.length ? args : (workData ? ['--data-root', workData] : []);
  const extraArgs = (process.env.NAI_WEBVIEW2_EXTRA_ARGS || '').trim();
  const spawnHost = port => spawn(exe, exeArgs, {
    stdio: 'ignore',
    env: {
      ...process.env,
      ...env,
      LOCALAPPDATA: workProfile,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}${extraArgs ? ' ' + extraArgs : ''}`,
    },
  });
  return {portPromise, profile: workProfile, dataRoot: workData, spawnHost};
}

export function cleanupLaunch({child, server, dirs = []}) {
  if (child?.pid) killTree(child.pid);
  server?.close();
  for (const dir of dirs) {
    try { if (dir) fs.rmSync(dir, {recursive: true, force: true}); } catch {}
  }
}
