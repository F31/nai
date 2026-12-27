// V6.1 night-studio 16-page walkthrough check (P0 1.1 / P8 9.1 evidence).
//
// Visits every page of the six-entry rail through the real shell (rail button
// -> in-group subnav button), asserts the page heading and subnav state,
// records interactive controls, shell banners, horizontal overflow and occluded
// controls, exercises the policy/media/model tabs including their declared
// "not connected" placeholder notes, and saves one 1440x900 screenshot per
// page and per placeholder tab. Output: <out>/pages.json and <out>/<host>-NN.png.
//
// Usage:
//   node scripts/check-v561-pages.mjs --host browser
//   node scripts/check-v561-pages.mjs --host webview2
//   node scripts/check-v561-pages.mjs --host both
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
const out = path.resolve(option('--out', 'target-windows/tmp/v561-pages'));
const exe = path.resolve(option('--exe', 'target-windows/build/debug/nai-v561-voice-workbench.exe'));
const jsonOut = path.resolve(option('--json', path.join(out, 'pages.json')));
const WIDTH = 1440;
const HEIGHT = 900;

// Page order matches the prototype's six-entry rail and in-group subnav.
// `tabs` lists the tabs a page must expose; `off` marks placeholder tabs whose
// visible note must admit that the backend capability is not connected yet.
// `selfLink` is an in-page button that must switch the tab (not reload the page).
const PAGES = [
  {name: '直播工作台', rail: '场控', sub: null, live: true},
  {name: '直播方案', rail: '方案', sub: '直播方案'},
  {name: '私有彩排', rail: '方案', sub: '私有彩排'},
  {name: '自主直播策略', rail: '智能体', sub: '自主直播策略', tabs: [
    {label: '基础策略'}, {label: '内容选择'}, {label: '互动规则'}, {label: 'AI 创作'},
    {label: '直播节奏', off: '未接入', selfLink: '安全与接管'},
    {label: '安全与接管'},
  ]},
  {name: '记忆中心', rail: '智能体', sub: '记忆中心'},
  {name: '知识库', rail: '内容', sub: '知识库'},
  {name: '媒体素材', rail: '内容', sub: '媒体素材', tabs: [
    {label: '视频库'}, {label: '图片', off: '尚未接入'}, {label: '音频', off: '尚未接入'}, {label: '预录动作', off: '尚未接入'},
  ]},
  {name: '直播复盘', rail: '复盘', sub: '直播复盘'},
  {name: '直播平台', rail: '设置', sub: '直播平台'},
  {name: '模型配置', rail: '设置', sub: '模型配置', tabs: [
    {label: 'TTS 语音模型'}, {label: 'LLM 文本模型'}, {label: '视频模型'}, {label: '任务分配'},
  ]},
  {name: '系统设置', rail: '设置', sub: '系统设置'},
  {name: '角色与人设', rail: '智能体', sub: '角色与人设'},
  {name: '技能管理', rail: '智能体', sub: '技能管理'},
  {name: '内容库', rail: '内容', sub: '内容库'},
  {name: 'AI 创作', rail: '内容', sub: 'AI 创作'},
  {name: '运行记录', rail: '复盘', sub: '运行记录'},
];

// Non-native previews show one shell banner; anything else is a real diagnostic.
const PREVIEW_BANNER = '网页预览不会调用模型';
// A fresh WebView2 data root has no video configuration yet, so the shell
// shows the setup diagnostic (VIDEO_CONFIG_REQUIRED) until a config is chosen.
const SETUP_BANNERS = ['视频尚未配置'];

const measureExpression = `(() => {
  const vw = window.innerWidth, vh = window.innerHeight;
  const clipped = el => {
    const r = el.getBoundingClientRect();
    if (getComputedStyle(el).position === 'fixed') return {left: r.left, top: r.top, right: r.right, bottom: r.bottom};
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
    return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none';
  };
  const describe = el => (el.textContent || el.getAttribute('aria-label') || el.getAttribute('placeholder') || '').replace(/\\s+/g, ' ').trim().slice(0, 32);
  const interactive = [...document.querySelectorAll('button, a[href], input, select, textarea, summary, [role="tab"], [role="button"]')].filter(visible);
  const occluded = [];
  for (const el of interactive) {
    const r = clipped(el);
    if (r.right > vw + 1 || r.left < -1) continue;
    if (r.top < 0 || r.bottom > vh) continue;
    const cx = Math.min(Math.max(r.left + r.width / 2, 0), vw - 1);
    const cy = Math.min(Math.max(r.top + r.height / 2, 0), vh - 1);
    const top = document.elementFromPoint(cx, cy);
    if (top && top !== el && !el.contains(top) && !top.contains(el)) {
      occluded.push({tag: el.tagName.toLowerCase(), text: describe(el), cover: top.tagName.toLowerCase() + (top.className ? '.' + String(top.className).split(' ')[0] : '')});
    }
  }
  const de = document.documentElement;
  const h1 = document.querySelector('.panel .title h1') || document.querySelector('.title h1');
  const sub = document.querySelector('.subnav button.subactive');
  const panel = document.querySelector('.panel');
  const banners = [...document.querySelectorAll('.banners > *')].filter(visible).map(el => ({role: el.getAttribute('role') || '', text: describe(el)}));
  return {
    viewport: {width: vw, height: vh},
    heading: h1 ? h1.textContent.trim() : null,
    subactive: sub ? sub.textContent.trim() : null,
    overflow: de.scrollWidth - de.clientWidth,
    occluded,
    interactive: interactive.length,
    banners,
    alerts: [...document.querySelectorAll('[role="alert"]')].filter(visible).map(describe),
    cards: panel ? panel.querySelectorAll('.card').length : 0,
    notes: panel ? [...panel.querySelectorAll('.note')].map(el => (el.textContent || '').replace(/\\s+/g, ' ').trim()) : [],
    text: panel ? (panel.textContent || '').replace(/\\s+/g, ' ').trim().slice(0, 8000) : '',
    tabs: [...document.querySelectorAll('[role="tab"]')].map(b => ({text: b.textContent.trim(), selected: b.getAttribute('aria-selected') === 'true'})),
    live: {
      nightgrid: !!document.querySelector('.nightgrid'),
      player: !!document.querySelector('.player'),
      director: !!document.querySelector('.director'),
      rightpane: !!document.querySelector('.rightpane'),
    },
    level: {
      fake: document.querySelectorAll('.meter, .waves').length,
      tags: [...document.querySelectorAll('.levelTag')].map(el => (el.textContent || '').trim()),
      samples: [...document.querySelectorAll('.device-samples')].map(el => (el.textContent || '').trim()),
      track: document.querySelectorAll('.sampleTrack').length,
    },
    modal: !!document.querySelector('.modal-layer'),
    skillcards: document.querySelectorAll('.panel .skillcard').length,
    trial: {
      query: !!document.querySelector('#policy-trial-query'),
      bench: [...document.querySelectorAll('.panel .card h2')].some(h => h.textContent.trim() === '策略试验台'),
      applied: [...document.querySelectorAll('.panel .card h2')].some(h => h.textContent.trim() === '已应用规则'),
      rows: (() => {
        const card = [...document.querySelectorAll('.panel .card')].find(c => (c.querySelector('h2')?.textContent || '').trim() === '已应用规则');
        return card ? card.querySelectorAll('.line').length : 0;
      })(),
      verdict: !!document.querySelector('.panel [aria-label="策略试算结果"]'),
    },
  };
})()`;

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

// Real native-host scenario for the unified unsaved-leave guard
// (workbench-navigation "未保存离开"): edit a TTS draft, leave via the rail,
// cancel (keeps draft and focus), trigger via a model tab, fail a save
// (stays on page with the error), discard (navigates and drops the draft),
// then edit again, save and leave (navigates and persists across reload).
async function runGuardScenario(cdp) {
  try {
    const first = await cdp.evaluate(`(async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const byText = (root, text) => [...root.querySelectorAll('button')].find(b => b.textContent.trim() === text);
      const setInput = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('input', {bubbles: true}));
      };
      const heading = () => { const h = document.querySelector('.panel .title h1'); return h ? h.textContent.trim() : null; };
      const modal = () => document.querySelector('.modal-layer');
      const rail = label => [...document.querySelectorAll('#side .rail button')].find(b => b.textContent.trim() === label);
      rail('设置').click(); await sleep(350);
      byText(document.querySelector('.subnav'), '模型配置').click(); await sleep(350);
      const ttsTab = [...document.querySelectorAll('[role="tab"]')].find(b => b.textContent.trim() === 'TTS 语音模型');
      if (ttsTab) ttsTab.click();
      await sleep(500);
      const nameInput = document.querySelector('#tts-profile-name');
      const modelInput = document.querySelector('#tts-voice-model');
      const initial = {heading: heading(), name: nameInput ? nameInput.value : null, model: modelInput ? modelInput.value : null};
      if (!nameInput || !modelInput) return {ok: false, error: 'TTS inputs missing', initial};
      setInput(nameInput, '守卫测试配置');
      await sleep(150);
      const plan = rail('方案');
      plan.focus();
      window.__guardFocus = plan;
      plan.click();
      await sleep(350);
      const dialog1 = modal();
      const cancelShown = !!dialog1 && dialog1.textContent.includes('未保存的修改') && dialog1.textContent.includes('语音模型配置');
      const stayed = heading() === '模型配置';
      const kept = document.querySelector('#tts-profile-name')?.value === '守卫测试配置';
      if (dialog1) byText(dialog1, '取消').click();
      await sleep(300);
      const cancelClosed = !modal();
      const draftKept = document.querySelector('#tts-profile-name')?.value === '守卫测试配置';
      const focusRestored = document.activeElement === window.__guardFocus;
      const llmTab = [...document.querySelectorAll('[role="tab"]')].find(b => b.textContent.trim() === 'LLM 文本模型');
      if (llmTab) llmTab.click();
      await sleep(350);
      const tabDialog = modal();
      const tabDialogOk = !!tabDialog && tabDialog.textContent.includes('未保存的修改');
      const selectedTab = [...document.querySelectorAll('[role="tab"]')].find(b => b.getAttribute('aria-selected') === 'true');
      const tabUnchanged = selectedTab?.textContent.trim() === 'TTS 语音模型';
      if (tabDialog) byText(tabDialog, '取消').click();
      await sleep(300);
      const tabCancelClosed = !modal();
      setInput(document.querySelector('#tts-voice-model'), '');
      await sleep(150);
      plan.focus();
      plan.click();
      await sleep(350);
      const dialog2 = modal();
      let failureError = null;
      if (dialog2) {
        byText(dialog2, '保存并离开').click();
        await sleep(900);
        const alert = modal() ? modal().querySelector('[role="alert"]') : null;
        failureError = alert ? alert.textContent.trim() : null;
      }
      const failureStayed = !!modal() && heading() === '模型配置';
      if (modal()) byText(modal(), '放弃并离开').click();
      await sleep(450);
      const discardedHeading = heading();
      rail('设置').click(); await sleep(350);
      byText(document.querySelector('.subnav'), '模型配置').click(); await sleep(500);
      const restoredName = document.querySelector('#tts-profile-name')?.value ?? null;
      const restoredModel = document.querySelector('#tts-voice-model')?.value ?? null;
      const ok = cancelShown && stayed && kept && cancelClosed && draftKept && focusRestored
        && tabDialogOk && tabUnchanged && tabCancelClosed && failureStayed
        && discardedHeading === '直播方案' && restoredName === initial.name && restoredModel === initial.model;
      return {ok, initial, cancelShown, stayed, kept, cancelClosed, draftKept, focusRestored,
        tabDialogOk, tabUnchanged, tabCancelClosed, failureStayed, failureError, discardedHeading, restoredName, restoredModel};
    })()`);
    const second = await cdp.evaluate(`(async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const byText = (root, text) => [...root.querySelectorAll('button')].find(b => b.textContent.trim() === text);
      const setInput = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('input', {bubbles: true}));
      };
      const heading = () => { const h = document.querySelector('.panel .title h1'); return h ? h.textContent.trim() : null; };
      const modal = () => document.querySelector('.modal-layer');
      const rail = label => [...document.querySelectorAll('#side .rail button')].find(b => b.textContent.trim() === label);
      const nameInput = document.querySelector('#tts-profile-name');
      if (!nameInput) return {ok: false, error: 'TTS name input missing'};
      setInput(nameInput, '夜航守卫验证');
      await sleep(150);
      rail('方案').click();
      await sleep(350);
      const dialog = modal();
      const dialogShown = !!dialog && dialog.textContent.includes('未保存的修改');
      let saveError = null;
      if (dialog) {
        byText(dialog, '保存并离开').click();
        const deadline = Date.now() + 4000;
        while (Date.now() < deadline && (modal() || heading() !== '直播方案')) await sleep(120);
        const alert = modal() ? modal().querySelector('[role="alert"]') : null;
        saveError = alert ? alert.textContent.trim() : null;
      }
      const navigated = !modal() && heading() === '直播方案';
      rail('设置').click(); await sleep(350);
      byText(document.querySelector('.subnav'), '模型配置').click(); await sleep(700);
      const select = document.querySelector('#tts-profile');
      const hasOption = !!select && [...select.options].some(option => option.value === '夜航守卫验证');
      if (hasOption) {
        Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(select, '夜航守卫验证');
        select.dispatchEvent(new Event('change', {bubbles: true}));
        await sleep(300);
      }
      const persistedName = document.querySelector('#tts-profile-name')?.value ?? null;
      const persisted = hasOption && persistedName === '夜航守卫验证';
      return {ok: dialogShown && navigated && persisted, dialogShown, navigated, saveError, hasOption, persistedName, persisted};
    })()`);
    const ok = !!first.ok && !!second.ok;
    console.log(`[webview2] unsaved-leave guard: ${ok ? 'ok' : 'FAIL'} ${JSON.stringify({first, second})}`);
    return {ok, first, second};
  } catch (error) {
    console.log(`[webview2] unsaved-leave guard: FAIL(${error.message})`);
    return {ok: false, error: error.message};
  }
}

// Real native-host scenario for the Runs page request ledger: the empty state
// on a fresh data root, unknown-request message, then start a session and
// record received/returned events in the review evidence panel, return to the
// Runs page, track the listed request and assert the rendered trace.
async function runLedgerScenario(cdp) {
  try {
    const result = await cdp.evaluate(`(async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const byText = (root, text) => root ? [...root.querySelectorAll('button')].find(b => b.textContent.trim() === text) : null;
      const setInput = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('input', {bubbles: true}));
      };
      const setSelect = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('change', {bubbles: true}));
      };
      const rail = label => [...document.querySelectorAll('#side .rail button')].find(b => b.textContent.trim() === label);
      const ledgerCard = () => [...document.querySelectorAll('.panel .card')].find(c => (c.querySelector('h2')?.textContent || '').includes('逐请求台账'));
      rail('复盘').click(); await sleep(350);
      byText(document.querySelector('.subnav'), '运行记录').click(); await sleep(700);
      const emptyNote = (ledgerCard()?.textContent || '').includes('尚未开始场次台账');
      setInput(document.querySelector('#ledger-request'), 'req-ledger-1');
      await sleep(100);
      byText(ledgerCard(), '追踪请求').click(); await sleep(600);
      const noSessionAlert = ledgerCard()?.querySelector('[role="alert"]')?.textContent.trim() || null;
      byText(document.querySelector('.title'), '直播复盘').click(); await sleep(600);
      setInput(document.querySelector('#evidence-session'), 'night-ledger-1');
      setInput(document.querySelector('#evidence-policy'), '1');
      byText(document.querySelector('.panel'), '开始场次台账').click(); await sleep(700);
      setInput(document.querySelector('#evidence-request'), 'req-ledger-1');
      await sleep(100);
      byText(document.querySelector('.panel'), '记录事件').click(); await sleep(600);
      setSelect(document.querySelector('#evidence-stage'), 'returned');
      await sleep(150);
      byText(document.querySelector('.panel'), '记录事件').click(); await sleep(700);
      const evidenceRecorded = (document.querySelector('.panel')?.textContent || '').includes('可追踪请求：req-ledger-1');
      byText(document.querySelector('.title'), '运行记录').click(); await sleep(700);
      const listed = (ledgerCard()?.textContent || '').includes('req-ledger-1');
      const line = [...(ledgerCard()?.querySelectorAll('.line') || [])].find(l => (l.textContent || '').includes('req-ledger-1'));
      byText(line, '追踪').click(); await sleep(700);
      const region = ledgerCard()?.querySelector('[aria-label="请求追踪结果"]');
      const traceText = (region?.textContent || '').replace(/\\s+/g, ' ').trim();
      const traceOk = !!region && traceText.includes('请求 req-ledger-1') && traceText.includes('收件 → 归位')
        && traceText.includes('已归位（本机）') && traceText.includes('设备采样未记录')
        && traceText.includes('调用 0（完成 0 / 失败 0） · 未调用');
      setInput(document.querySelector('#ledger-request'), 'req-missing');
      await sleep(100);
      byText(ledgerCard(), '追踪请求').click(); await sleep(600);
      const missingAlert = ledgerCard()?.querySelector('[role="alert"]')?.textContent.trim() || null;
      const unknownMessage = '当前场次没有这个请求 ID；请核对后重试。';
      const ok = emptyNote && noSessionAlert === '尚未开始场次台账；请先到直播复盘开始场次。'
        && evidenceRecorded && listed && traceOk && missingAlert === unknownMessage;
      return {ok, emptyNote, noSessionAlert, evidenceRecorded, listed, traceOk, traceText, missingAlert};
    })()`);
    const shot = await cdp.send('Page.captureScreenshot', {format: 'png'});
    const file = path.join(out, 'ledger-trace.png');
    fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
    result.screenshot = path.relative(process.cwd(), file);
    console.log(`[webview2] request ledger: ${result.ok ? 'ok' : 'FAIL'} ${JSON.stringify(result)}`);
    return result;
  } catch (error) {
    console.log(`[webview2] request ledger: FAIL(${error.message})`);
    return {ok: false, error: error.message};
  }
}

// Real native-host scenario for the Skills page: after the ledger scenario
// started session `night-ledger-1`, all seven skill cards must list input,
// permission, cost, dependency and disabled reason from live local status;
// the memory and evidence skills are ready while the unconfigured ones name
// their blocking state, and no fake toggles exist inside the cards.
async function runSkillsScenario(cdp) {
  try {
    const result = await cdp.evaluate(`(async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const byText = (root, text) => root ? [...root.querySelectorAll('button')].find(b => b.textContent.trim() === text) : null;
      const rail = label => [...document.querySelectorAll('#side .rail button')].find(b => b.textContent.trim() === label);
      rail('智能体').click(); await sleep(300);
      byText(document.querySelector('.subnav'), '技能管理').click(); await sleep(300);
      const deadline = Date.now() + 6000;
      while (Date.now() < deadline && document.querySelectorAll('.panel .skillcard').length !== 7) await sleep(150);
      const read = () => [...document.querySelectorAll('.panel .skillcard')].map(card => {
        const lines = {};
        for (const line of card.querySelectorAll('.line')) {
          const label = line.querySelector('b')?.textContent.trim() || '';
          if (label) lines[label] = (line.querySelector('p')?.textContent || '').trim();
        }
        return {
          name: card.querySelector('h2')?.textContent.trim() || '',
          state: card.querySelector('.cardhead .tag')?.textContent.trim() || '',
          lines,
          controls: card.querySelectorAll('input, select, textarea, [role="switch"]').length,
        };
      });
      const rows = read();
      const byName = Object.fromEntries(rows.map(row => [row.name, row]));
      const labels = ['输入', '权限', '成本', '依赖', '停用原因'];
      const fieldsOk = rows.length === 7 && rows.every(row => labels.every(label => (row.lines[label] || '').length > 0));
      const noFakeToggles = rows.length === 7 && rows.every(row => row.controls === 0);
      const memory = byName['七域记忆'];
      const evidence = byName['复盘证据'];
      const interact = byName['实时互动'];
      const library = byName['授权内容库'];
      const qa = byName['观众问答'];
      const story = byName['故事创作'];
      const unattended = byName['无人值守'];
      const reason = row => (row && row.lines['停用原因']) || '';
      const input = row => (row && row.lines['输入']) || '';
      const memoryOk = !!memory && memory.state === '可用' && reason(memory) === '无' && input(memory).includes('域 7');
      const evidenceOk = !!evidence && evidence.state === '可用' && reason(evidence) === '无' && input(evidence).includes('场次 night-ledger-1');
      const interactOk = !!interact && interact.state === '受限' && reason(interact) === '弹幕收件未启动';
      const libraryOk = !!library && library.state === '受限' && reason(library) === '未授权任何内容目录';
      const qaOk = !!qa && qa.state === '受限' && reason(qa) === '尚未发布已确认 FAQ';
      const storyOk = !!story && story.state === '受限' && reason(story) === '文本模型未授权';
      const unattendedOk = !!unattended && unattended.state === '受限' && reason(unattended) === '未开始无人值守会话';
      const summary = (document.querySelector('.panel .card .row.wrap')?.textContent || '').replace(/\\s+/g, ' ').trim();
      const summaryOk = summary.includes('可用 2') && summary.includes('受限 5') && summary.includes('共 7 项');
      const order = rows.map(row => row.name);
      const orderOk = JSON.stringify(order) === JSON.stringify(['观众问答','实时互动','授权内容库','故事创作','七域记忆','无人值守','复盘证据']);
      const refresh = byText(document.querySelector('.panel .card'), '刷新');
      if (refresh) refresh.click();
      await sleep(400);
      const deadline2 = Date.now() + 6000;
      while (Date.now() < deadline2 && document.querySelectorAll('.panel .skillcard').length !== 7) await sleep(150);
      const afterRefresh = document.querySelectorAll('.panel .skillcard').length === 7;
      const ok = fieldsOk && noFakeToggles && memoryOk && evidenceOk && interactOk && libraryOk
        && qaOk && storyOk && unattendedOk && summaryOk && orderOk && afterRefresh;
      return {ok, fieldsOk, noFakeToggles, memoryOk, evidenceOk, interactOk, libraryOk, qaOk, storyOk,
        unattendedOk, summaryOk, orderOk, afterRefresh, summary,
        states: rows.map(row => ({name: row.name, state: row.state}))};
    })()`);
    const shot = await cdp.send('Page.captureScreenshot', {format: 'png'});
    const file = path.join(out, 'skills-state.png');
    fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
    result.screenshot = path.relative(process.cwd(), file);
    console.log(`[webview2] skills state: ${result.ok ? 'ok' : 'FAIL'} ${JSON.stringify(result)}`);
    return result;
  } catch (error) {
    console.log(`[webview2] skills state: FAIL(${error.message})`);
    return {ok: false, error: error.message};
  }
}

// Real native-host scenario for the policy trial bench: publish one confirmed
// FAQ through the Knowledge page UI, then open the Policy page and check the
// applied-rules snapshot plus two read-only previews (hit and miss) from the
// real FAQ preview command without queueing any task.
async function runPolicyTrialScenario(cdp) {
  try {
    const result = await cdp.evaluate(`(async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const byText = (root, text) => root ? [...root.querySelectorAll('button')].find(b => b.textContent.trim() === text) : null;
      const setInput = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('input', {bubbles: true}));
      };
      const setTextarea = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('input', {bubbles: true}));
      };
      const rail = label => [...document.querySelectorAll('#side .rail button')].find(b => b.textContent.trim() === label);
      const cardByTitle = title => [...document.querySelectorAll('.panel .card')].find(c => (c.querySelector('h2')?.textContent || '').trim() === title);
      const faqCard = () => [...document.querySelectorAll('.panel section')].find(s => (s.querySelector('h2')?.textContent || '').trim() === '已确认 FAQ');
      let wait;

      // 1. Publish one confirmed FAQ through the real Knowledge page UI.
      rail('内容').click(); await sleep(300);
      byText(document.querySelector('.subnav'), '知识库').click(); await sleep(500);
      wait = Date.now() + 6000;
      while (Date.now() < wait && !(byText(faqCard(), '添加问答') && !byText(faqCard(), '添加问答').disabled)) await sleep(150);
      byText(faqCard(), '添加问答').click(); await sleep(250);
      setInput(document.querySelector('#faq-question-0'), '这款商品多少钱？');
      setTextarea(document.querySelector('#faq-answer-0'), '我们这款商品 99 元。');
      await sleep(200);
      byText(faqCard(), '保存草稿').click();
      wait = Date.now() + 5000;
      while (Date.now() < wait && !(byText(faqCard(), '发布 FAQ') && !byText(faqCard(), '发布 FAQ').disabled)) await sleep(150);
      const draftSaved = (faqCard()?.textContent || '').includes('草稿待发布');
      byText(faqCard(), '发布 FAQ').click();
      wait = Date.now() + 5000;
      while (Date.now() < wait && !((faqCard()?.textContent || '').includes('当前发布版本 1'))) await sleep(150);
      const published = (faqCard()?.textContent || '').includes('当前发布版本 1');

      // 2. Policy page: applied rules snapshot and trial bench.
      rail('智能体').click(); await sleep(300);
      byText(document.querySelector('.subnav'), '自主直播策略').click(); await sleep(500);
      wait = Date.now() + 16000;
      while (Date.now() < wait && !(document.querySelector('#policy-trial-query') && cardByTitle('已应用规则')?.querySelectorAll('.line').length >= 8)) await sleep(150);
      const appliedText = (cardByTitle('已应用规则')?.textContent || '').replace(/\\s+/g, ' ').trim();
      const appliedOk = appliedText.includes('混合（先查 FAQ，未命中交文本模型）')
        && appliedText.includes('已发布修订 1 · 1 条') && appliedText.includes('未配置（未激活模型）');
      const bench = () => cardByTitle('策略试验台');
      const verdict = () => bench()?.querySelector('[aria-label="策略试算结果"]');
      const inboxBefore = await window.__TAURI__.core.invoke('v561_live_inbox', {action: 'status'});

      // 3. Hit: the published FAQ is an exact answer.
      setTextarea(document.querySelector('#policy-trial-query'), '这款商品多少钱？');
      await sleep(200);
      byText(bench(), '测试已应用规则').click();
      wait = Date.now() + 5000;
      while (Date.now() < wait && !verdict()) await sleep(150);
      const hitText = (verdict()?.textContent || '').replace(/\\s+/g, ' ').trim();
      const hitOk = hitText.includes('命中已确认 FAQ，可回答（FAQ 修订 1）')
        && hitText.includes('混合模式：先命中 FAQ，直接回答，不再调用文本模型。')
        && hitText.includes('候选答案：我们这款商品 99 元。');

      // 4. Miss: no FAQ match falls through to the text model, which is unconfigured.
      setTextarea(document.querySelector('#policy-trial-query'), '退款怎么申请？');
      await sleep(200);
      byText(bench(), '测试已应用规则').click();
      await sleep(200);
      wait = Date.now() + 5000;
      while (Date.now() < wait && !((verdict()?.textContent || '').includes('无已确认 FAQ 匹配'))) await sleep(150);
      const missText = (verdict()?.textContent || '').replace(/\\s+/g, ' ').trim();
      const missOk = missText.includes('无已确认 FAQ 匹配')
        && missText.includes('混合模式：未命中 FAQ 时交由文本模型；当前文本模型未配置，不会生成回复。')
        && !missText.includes('候选答案');
      const inboxAfter = await window.__TAURI__.core.invoke('v561_live_inbox', {action: 'status'});
      const noTaskSubmitted = (inboxBefore.review ?? null) === null && (inboxAfter.review ?? null) === null
        && (inboxAfter.comments || []).length === 0 && (inboxBefore.queued_reviews ?? 0) === 0
        && (inboxAfter.queued_reviews ?? 0) === 0;

      // 5. Pre-save diff preview on the 互动规则 tab; restore the field without saving.
      const interactTab = [...document.querySelectorAll('[role="tab"]')].find(b => b.textContent.trim() === '互动规则');
      interactTab.click();
      wait = Date.now() + 6000;
      while (Date.now() < wait && !(document.querySelector('#gift-ordinary-text') && !document.querySelector('#gift-ordinary-text').disabled)) await sleep(150);
      const ordinaryInput = document.querySelector('#gift-ordinary-text');
      const originalOrdinary = ordinaryInput.value;
      setInput(ordinaryInput, originalOrdinary + '！');
      await sleep(250);
      const diffBox = document.querySelector('.panel [aria-label="待应用修改"]');
      const diffText = (diffBox?.textContent || '').replace(/\\s+/g, ' ').trim();
      const diffShown = !!diffBox && diffText.includes('待应用修改 1 项') && diffText.includes('普通礼物话术')
        && diffText.includes(originalOrdinary + ' → ' + originalOrdinary + '！');
      setInput(document.querySelector('#gift-ordinary-text'), originalOrdinary);
      await sleep(250);
      const diffCleared = !document.querySelector('.panel [aria-label="待应用修改"]');
      const diffOk = diffShown && diffCleared;

      // 6. Revisioned apply: save through the UI, reject stale and unversioned writes, then restore.
      const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
      const giftCard = () => [...document.querySelectorAll('.panel section')].find(s => (s.querySelector('h2')?.textContent || '').trim() === '互动致谢');
      const before = await invoke('v561_live_inbox', {action: 'status'});
      const startRevision = before.gift_revision;
      setInput(document.querySelector('#gift-ordinary-text'), originalOrdinary + '！');
      await sleep(250);
      const draftDiffText = (document.querySelector('.panel [aria-label="待应用修改"]')?.textContent || '').replace(/\\s+/g, ' ').trim();
      const draftRevisionShown = draftDiffText.includes('修订 ' + startRevision + ' → ' + (startRevision + 1));
      const expectedTrial = originalOrdinary.replaceAll('{昵称}', '观众').replaceAll('{礼物}', '鲜花') + '！';
      const giftTrialRun = document.querySelector('#gift-trial-run');
      const giftTrialLabel = (giftTrialRun?.textContent || '').trim();
      giftTrialRun.click();
      await sleep(250);
      const giftTrialText = (giftCard()?.querySelector('[aria-label="致谢试算结果"]')?.textContent || '').replace(/\\s+/g, ' ').trim();
      const afterGiftTrial = await invoke('v561_live_inbox', {action: 'status'});
      const giftTrialShown = giftTrialLabel === '试算草稿'
        && giftTrialText.includes('命中规则：普通礼物话术（未命中重点礼物名称 未指定）')
        && giftTrialText.includes('试算输出：' + expectedTrial)
        && giftTrialText.includes('草稿尚未生效');
      const giftTrialNotApplied = afterGiftTrial.gift_revision === startRevision
        && afterGiftTrial.gift_policy?.ordinary === originalOrdinary;
      const giftTrialOk = giftTrialShown && giftTrialNotApplied;
      byText(giftCard(), '保存互动致谢策略').click();
      wait = Date.now() + 5000;
      let savedStatus = before;
      while (Date.now() < wait && savedStatus.gift_revision !== startRevision + 1) {
        await sleep(150);
        savedStatus = await invoke('v561_live_inbox', {action: 'status'});
      }
      const savedRevision = savedStatus.gift_revision === startRevision + 1;
      const savedValue = savedStatus.gift_policy?.ordinary === originalOrdinary + '！';
      const savedText = (giftCard()?.textContent || '');
      const savedShown = savedText.includes('当前已应用修订 ' + (startRevision + 1))
        && savedText.includes('生效点：下一次致谢判定起（不中断当前在途播放）')
        && !giftCard()?.querySelector('[aria-label="待应用修改"]');
      let staleError = '';
      try {
        await invoke('v561_live_inbox', {
          action: 'configure_gifts',
          giftPolicy: {...savedStatus.gift_policy, ordinary: '不应写入{礼物}'},
          expectedRevision: startRevision,
        });
      } catch (error) { staleError = String(error); }
      const afterStale = await invoke('v561_live_inbox', {action: 'status'});
      const staleRejected = staleError === 'POLICY_REVISION_STALE'
        && afterStale.gift_revision === savedStatus.gift_revision
        && afterStale.gift_policy?.ordinary === originalOrdinary + '！';
      let missingError = '';
      try {
        await invoke('v561_live_inbox', {action: 'configure_conversation', conversationPreferences: afterStale.conversation_preferences});
      } catch (error) { missingError = String(error); }
      const unversionedRejected = missingError === 'POLICY_REVISION_REQUIRED';
      setInput(document.querySelector('#gift-ordinary-text'), originalOrdinary);
      await sleep(250);
      byText(giftCard(), '保存互动致谢策略').click();
      wait = Date.now() + 5000;
      let restoredStatus = afterStale;
      while (Date.now() < wait && restoredStatus.gift_revision !== startRevision + 2) {
        await sleep(150);
        restoredStatus = await invoke('v561_live_inbox', {action: 'status'});
      }
      const restoredRevision = restoredStatus.gift_revision === startRevision + 2;
      const restoredText = restoredStatus.gift_policy?.ordinary === originalOrdinary;
      const conversationUntouched = restoredStatus.conversation_revision === before.conversation_revision;
      setInput(document.querySelector('#gift-ordinary-text'), '缺少占位');
      await sleep(250);
      const problemBox = giftCard()?.querySelector('[aria-label="致谢草稿校验"]');
      const giftProblemsText = (problemBox?.textContent || '').replace(/\\s+/g, ' ').trim();
      const trialButton = document.querySelector('#gift-trial-run');
      const giftValidationShown = !!problemBox
        && giftProblemsText.includes('当前草稿有 1 项校验问题')
        && giftProblemsText.includes('普通礼物话术必须包含 {礼物}。')
        && !!trialButton && trialButton.disabled === true;
      setInput(document.querySelector('#gift-ordinary-text'), originalOrdinary);
      await sleep(250);
      const giftValidationCleared = !giftCard()?.querySelector('[aria-label="致谢草稿校验"]')
        && document.querySelector('#gift-trial-run')?.disabled === false;
      const afterValidation = await invoke('v561_live_inbox', {action: 'status'});
      const giftValidationOk = giftValidationShown && giftValidationCleared
        && afterValidation.gift_revision === restoredStatus.gift_revision
        && afterValidation.gift_policy?.ordinary === originalOrdinary;
      const revisionOk = draftRevisionShown && savedRevision && savedValue && savedShown
        && staleRejected && unversionedRejected && restoredRevision && restoredText && conversationUntouched;

      // 7. Draft-mode trial (read-only) then explicit apply as a conversation revision, then restore.
      const setSelect = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('change', {bubbles: true}));
      };
      const draftVerdict = () => bench()?.querySelector('[aria-label="草稿试算结果"]');
      const applyResultText = () => (bench()?.querySelector('[aria-label="草稿应用结果"]')?.textContent || '').replace(/\\s+/g, ' ').trim();
      const convStart = restoredStatus.conversation_revision;
      const giftRevBeforeDraft = restoredStatus.gift_revision;
      setTextarea(document.querySelector('#policy-trial-query'), '退款怎么申请？');
      await sleep(200);
      const draftSelect = document.querySelector('#policy-trial-draft-mode');
      const initialDraftMode = draftSelect?.value;
      setSelect(draftSelect, 'business');
      await sleep(250);
      byText(bench(), '试算草稿规则').click();
      wait = Date.now() + 5000;
      while (Date.now() < wait && !draftVerdict()) await sleep(150);
      const draftText = (draftVerdict()?.textContent || '').replace(/\\s+/g, ' ').trim();
      const draftShown = initialDraftMode === 'mixed'
        && draftText.includes('试算草稿互动模式：业务问答（当前已应用：混合）')
        && draftText.includes('业务问答模式只回答已发布 FAQ；未命中不会回答。')
        && draftText.includes('草稿尚未生效')
        && !draftText.includes('候选答案');
      const afterDraftTrial = await invoke('v561_live_inbox', {action: 'status'});
      const draftNotApplied = afterDraftTrial.conversation_revision === convStart
        && afterDraftTrial.conversation_preferences?.mode === 'mixed';
      const applyBtn = document.querySelector('#policy-trial-apply-draft');
      const applyLabel = (applyBtn?.textContent || '').trim();
      applyBtn.click();
      wait = Date.now() + 5000;
      let afterDraftApply = afterDraftTrial;
      while (Date.now() < wait && !(afterDraftApply.conversation_revision === convStart + 1 && afterDraftApply.conversation_preferences?.mode === 'business')) {
        await sleep(150);
        afterDraftApply = await invoke('v561_live_inbox', {action: 'status'});
      }
      await sleep(250);
      const firstApplyText = applyResultText();
      const draftApplied = applyLabel === '应用草稿为修订 ' + (convStart + 1)
        && afterDraftApply.conversation_revision === convStart + 1
        && afterDraftApply.conversation_preferences?.mode === 'business'
        && afterDraftApply.gift_revision === giftRevBeforeDraft
        && firstApplyText.includes('草稿已应用为修订 ' + (convStart + 1) + '。生效点：下一次回复判定起（不中断当前在途播放）。');
      const appliedRulesText = (cardByTitle('已应用规则')?.textContent || '').replace(/\\s+/g, ' ').trim();
      const draftAppliedShown = appliedRulesText.includes('业务问答（只回答已发布 FAQ）')
        && appliedRulesText.includes('互动修订 ' + (convStart + 1));
      setSelect(document.querySelector('#policy-trial-draft-mode'), 'mixed');
      await sleep(250);
      byText(bench(), '应用草稿为修订 ' + (convStart + 2)).click();
      wait = Date.now() + 5000;
      let afterDraftRestore = afterDraftApply;
      while (Date.now() < wait && !(afterDraftRestore.conversation_revision === convStart + 2 && afterDraftRestore.conversation_preferences?.mode === 'mixed')) {
        await sleep(150);
        afterDraftRestore = await invoke('v561_live_inbox', {action: 'status'});
      }
      const draftRestored = afterDraftRestore.conversation_revision === convStart + 2
        && afterDraftRestore.conversation_preferences?.mode === 'mixed'
        && afterDraftRestore.gift_revision === giftRevBeforeDraft;
      const draftOk = draftShown && draftNotApplied && draftApplied && draftAppliedShown && draftRestored;

      const ok = draftSaved && published && appliedOk && hitOk && missOk && noTaskSubmitted && diffOk && revisionOk && draftOk && giftTrialOk && giftValidationOk;
      return {ok, draftSaved, published, appliedOk, hitOk, missOk, noTaskSubmitted, diffOk, diffShown, diffCleared, revisionOk, draftRevisionShown, savedRevision, savedValue, savedShown, staleRejected, staleError, unversionedRejected, missingError, restoredRevision, restoredText, conversationUntouched, giftTrialOk, giftTrialShown, giftTrialNotApplied, giftTrialText, giftValidationOk, giftProblemsText, draftOk, draftShown, draftNotApplied, draftApplied, applyLabel, draftAppliedShown, draftRestored, draftText, firstApplyText, lastApplyText: applyResultText(), conversationStart: convStart, conversationAppliedRevision: afterDraftApply.conversation_revision, conversationRestoredRevision: afterDraftRestore.conversation_revision, appliedText, hitText, missText, diffText, draftDiffText};
    })()`);
    const shot = await cdp.send('Page.captureScreenshot', {format: 'png'});
    const file = path.join(out, 'policy-trial.png');
    fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
    result.screenshot = path.relative(process.cwd(), file);
    console.log(`[webview2] policy trial: ${result.ok ? 'ok' : 'FAIL'} ${JSON.stringify(result)}`);
    return result;
  } catch (error) {
    console.log(`[webview2] policy trial: FAIL(${error.message})`);
    return {ok: false, error: error.message};
  }
}

// Real native-host scenario for 角色试读 (角色与人设): the card now edits the
// reply rules, blocked words, reply limit and refusal line alongside the
// persona, and a draft trial checks a simulated comment (and optional model
// reply) against the same deterministic gates as the host without saving.
// Draft values stay in the form until an explicit revisioned save; the save
// path and restore are both checked so the data root keeps its original rules.
async function runPersonaTrialScenario(cdp) {
  try {
    const result = await cdp.evaluate(`(async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const byText = (root, text) => root ? [...root.querySelectorAll('button')].find(b => b.textContent.trim() === text) : null;
      const setInput = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('input', {bubbles: true}));
      };
      const setTextarea = (el, value) => {
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el, value);
        el.dispatchEvent(new Event('input', {bubbles: true}));
      };
      const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
      const rail = label => [...document.querySelectorAll('#side .rail button')].find(b => b.textContent.trim() === label);
      const card = () => [...document.querySelectorAll('.panel section')].find(s => (s.querySelector('h2')?.textContent || '').trim() === '评论互动');
      const clean = text => (text || '').replace(/\\s+/g, ' ').trim();
      const resultText = () => clean(card()?.querySelector('[aria-label="角色试读结果"]')?.textContent);
      const problemText = () => clean(card()?.querySelector('[aria-label="角色试读校验"]')?.textContent);
      let wait;

      rail('智能体').click(); await sleep(300);
      byText(document.querySelector('.subnav'), '角色与人设').click(); await sleep(500);
      wait = Date.now() + 8000;
      while (Date.now() < wait && !(document.querySelector('#persona-trial-run')
        && document.querySelector('#conversation-rules') && !document.querySelector('#conversation-rules').disabled)) await sleep(150);
      const before = await invoke('v561_live_inbox', {action: 'status'});
      const startRevision = before.conversation_revision;
      const original = before.conversation_preferences || {};
      const originalRules = original.rules || '';
      const originalWords = (original.blocked_words || []).join('\\n');
      const modeLabel = {business: '业务问答', chat: '闲聊', mixed: '混合'}[original.mode || 'mixed'] || '混合';
      const runTrial = async (comment, reply) => {
        setTextarea(document.querySelector('#persona-trial-comment'), comment);
        setTextarea(document.querySelector('#persona-trial-reply'), reply);
        await sleep(200);
        byText(card(), '试读当前草稿').click();
        await sleep(250);
      };

      // 1. Draft blocked words are only in the form: a blocked comment skips
      //    before FAQ/model routing and no revision or persisted value changes.
      setTextarea(document.querySelector('#conversation-blocked-words'), '加微信\\n刷单');
      await runTrial('主播加微信聊', '');
      const commentText = resultText();
      const blockedComment = commentText.includes('评论被跳过，不回应（rule_blocked）')
        && commentText.includes('评论命中屏蔽词：「加微信」')
        && commentText.includes('不进入「' + modeLabel + '」分流')
        && commentText.includes('草稿尚未生效：仅为试读，不保存、不播报、不修改已应用修订 ' + startRevision);
      const afterTrial = await invoke('v561_live_inbox', {action: 'status'});
      const draftNotSaved = afterTrial.conversation_revision === startRevision
        && JSON.stringify(afterTrial.conversation_preferences?.blocked_words || []) === JSON.stringify(original.blocked_words || []);

      // 2. Reply gate: the 16-char draft cap and a blocked word both block.
      setInput(document.querySelector('#conversation-max-chars'), '16');
      await runTrial('你好，今天播什么？', '欢迎加微信了解详情，喜欢就点个关注吧！');
      const blockedReplyText = resultText();
      const refusalLine = (original.refusal ? '播报拒答话术「' : '播报默认拒答话术「')
        + (original.refusal || '这个话题不方便回应，我们聊点别的。') + '」';
      const replyBlocked = blockedReplyText.includes('模拟回复不会播报（reply_blocked）')
        && blockedReplyText.includes('超过单条字数上限 16 字')
        && blockedReplyText.includes('模拟回复命中屏蔽词：「加微信」')
        && blockedReplyText.includes(refusalLine);

      // 3. Passing reply against the draft cap.
      await runTrial('你好，今天播什么？', '你好，欢迎来到直播间！');
      const passedReplyText = resultText();
      const replyPassed = passedReplyText.includes('模拟回复通过出口守门，可进入播报')
        && passedReplyText.includes('未超过上限 16 字')
        && passedReplyText.includes(refusalLine)
        && !passedReplyText.includes('不会播报');

      // 4. Out-of-range cap shows the draft problem and disables the trial.
      setInput(document.querySelector('#conversation-max-chars'), '200');
      await sleep(250);
      const problem = problemText();
      const trialButton = document.querySelector('#persona-trial-run');
      const validationShown = problem.includes('当前草稿有 1 项校验问题')
        && problem.includes('单条回复字数上限须为 16–96 的整数。')
        && !!trialButton && trialButton.disabled === true;
      setInput(document.querySelector('#conversation-max-chars'), original.max_reply_chars == null ? '' : String(original.max_reply_chars));
      await sleep(250);
      const validationCleared = !problemText()
        && document.querySelector('#persona-trial-run')?.disabled === false;
      const stillNotSaved = (await invoke('v561_live_inbox', {action: 'status'})).conversation_revision === startRevision;

      // 5. Explicit save persists rules + blocked words as the next revision; restore.
      setTextarea(document.querySelector('#conversation-rules'), '不比较竞对价格，不承诺时效。');
      setTextarea(document.querySelector('#conversation-blocked-words'), '加微信');
      await sleep(250);
      const expectedChanges = (originalRules === '不比较竞对价格，不承诺时效。' ? 0 : 1) + (originalWords === '加微信' ? 0 : 1);
      const draftDiff = clean(card()?.querySelector('[aria-label="待应用修改"]')?.textContent);
      const diffShown = draftDiff.includes('待应用修改 ' + expectedChanges + ' 项')
        && draftDiff.includes('修订 ' + startRevision + ' → ' + (startRevision + 1))
        && draftDiff.includes('回复规则：')
        && draftDiff.includes('出口屏蔽词：');
      byText(card(), '保存评论互动设置').click();
      wait = Date.now() + 5000;
      let savedStatus = afterTrial;
      while (Date.now() < wait && savedStatus.conversation_revision !== startRevision + 1) {
        await sleep(150);
        savedStatus = await invoke('v561_live_inbox', {action: 'status'});
      }
      const saved = savedStatus.conversation_revision === startRevision + 1
        && (savedStatus.conversation_preferences?.rules || '') === '不比较竞对价格，不承诺时效。'
        && JSON.stringify(savedStatus.conversation_preferences?.blocked_words || []) === JSON.stringify(['加微信'])
        && clean(card()?.textContent).includes('互动设置已保存为修订 ' + (startRevision + 1) + '。生效点：下一次回复判定起。')
        && !card()?.querySelector('[aria-label="待应用修改"]');
      setTextarea(document.querySelector('#conversation-rules'), originalRules);
      setTextarea(document.querySelector('#conversation-blocked-words'), originalWords);
      await sleep(250);
      byText(card(), '保存评论互动设置').click();
      wait = Date.now() + 5000;
      let restoredStatus = savedStatus;
      while (Date.now() < wait && restoredStatus.conversation_revision !== startRevision + 2) {
        await sleep(150);
        restoredStatus = await invoke('v561_live_inbox', {action: 'status'});
      }
      const restored = restoredStatus.conversation_revision === startRevision + 2
        && (restoredStatus.conversation_preferences?.rules || '') === originalRules
        && (restoredStatus.conversation_preferences?.blocked_words || []).join('、') === (original.blocked_words || []).join('、');

      const ok = blockedComment && draftNotSaved && replyBlocked && replyPassed && validationShown && validationCleared && stillNotSaved && diffShown && saved && restored;
      return {ok, blockedComment, draftNotSaved, replyBlocked, replyPassed, validationShown, validationCleared, stillNotSaved, diffShown, saved, restored, commentText, blockedReplyText, passedReplyText, problem, draftDiff, startRevision, savedRevision: savedStatus.conversation_revision, restoredRevision: restoredStatus.conversation_revision};
    })()`);
    const shot = await cdp.send('Page.captureScreenshot', {format: 'png'});
    const file = path.join(out, 'persona-trial.png');
    fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
    result.screenshot = path.relative(process.cwd(), file);
    console.log(`[webview2] persona trial: ${result.ok ? 'ok' : 'FAIL'} ${JSON.stringify(result)}`);
    return result;
  } catch (error) {
    console.log(`[webview2] persona trial: FAIL(${error.message})`);
    return {ok: false, error: error.message};
  }
}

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

async function waitForShell(cdp, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if (await cdp.evaluate(`!!document.querySelector('#side .rail')`)) return;
    } catch {}
    await sleep(250);
  }
  throw new Error('night shell did not render');
}

async function clickButton(cdp, scope, text) {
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

async function clickTab(cdp, label) {
  const clicked = await cdp.evaluate(`(() => {
    const b = [...document.querySelectorAll('[role="tab"]')].find(x => x.textContent.trim() === ${JSON.stringify(label)});
    if (!b) return false;
    b.click();
    return true;
  })()`);
  if (!clicked) throw new Error('tab not found: ' + label);
}

async function inspectPage(cdp, index, page, hostLabel, results) {
  const tag = `${hostLabel}-${String(index).padStart(2, '0')}`;
  const failures = [];
  await clickButton(cdp, '#side .rail', page.rail);
  await sleep(250);
  if (page.sub) {
    await clickButton(cdp, '.subnav', page.sub);
    await sleep(350);
  }
  await sleep(350);
  if (page.name === '技能管理' && hostLabel === 'webview2') {
    const deadline = Date.now() + 6000;
    while (Date.now() < deadline) {
      const count = await cdp.evaluate(`document.querySelectorAll('.panel .skillcard').length`);
      if (count === 7) break;
      await sleep(150);
    }
    await sleep(150);
  }
  if (page.name === '自主直播策略' && hostLabel === 'webview2') {
    // The first snapshot read can queue behind a slow startup write on a fresh
    // data root; wait longer and click the card's refresh once if it errored.
    const deadline = Date.now() + 16000;
    let retried = false;
    while (Date.now() < deadline) {
      const state = await cdp.evaluate(`(() => {
        const card = [...document.querySelectorAll('.panel .card')].find(c => (c.querySelector('h2')?.textContent || '').trim() === '已应用规则');
        return {
          ready: !!document.querySelector('#policy-trial-query') && !!card && card.querySelectorAll('.line').length >= 8,
          error: !!document.querySelector('.panel .card [role="alert"]'),
        };
      })()`);
      if (state.ready) break;
      if (state.error && !retried) {
        retried = true;
        await cdp.evaluate(`(() => {
          const card = [...document.querySelectorAll('.panel .card')].find(c => (c.querySelector('h2')?.textContent || '').trim() === '策略试验台');
          const button = card ? [...card.querySelectorAll('button')].find(b => /刷新|重新读取|读取中/.test(b.textContent || '')) : null;
          if (button) button.click();
          return !!button;
        })()`);
      }
      await sleep(150);
    }
    await sleep(150);
  }
  const metrics = await cdp.evaluate(measureExpression);
  const shot = await cdp.send('Page.captureScreenshot', {format: 'png'});
  const file = path.join(out, `${tag}.png`);
  fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
  if (page.live) {
    const ok = metrics.live.nightgrid && metrics.live.player && metrics.live.director && metrics.live.rightpane;
    if (!ok) failures.push('live workbench regions missing');
    if (metrics.level.fake !== 0) failures.push(`fake level elements ${metrics.level.fake}`);
    if (!metrics.level.tags.some(t => t.includes('设备电平不可用'))) failures.push('device level unavailable note missing');
    if (metrics.level.track !== 1) failures.push(`device sample track ${metrics.level.track}`);
    if (metrics.level.samples.length !== 1) failures.push(`device sample readout ${metrics.level.samples.length}`);
    else if (!/^(设备采样未回报|设备采样 已播 \d+ \/ \d+)$/.test(metrics.level.samples[0])) failures.push(`device sample readout text: ${metrics.level.samples[0]}`);
  } else {
    if (metrics.heading !== page.name) failures.push(`heading ${JSON.stringify(metrics.heading)}`);
    if (metrics.subactive !== page.name) failures.push(`subnav ${JSON.stringify(metrics.subactive)}`);
  }
  if (metrics.overflow > 0) failures.push(`overflow ${metrics.overflow}px`);
  if (metrics.occluded.length) failures.push(`occluded ${metrics.occluded.length}`);
  if (page.name === '运行记录') {
    const notes = metrics.notes || [];
    if (hostLabel === 'browser' && !notes.some(n => n.includes('逐请求台账仅在桌面宿主可用'))) failures.push('ledger offline note missing');
    if (hostLabel === 'webview2' && !notes.some(n => n.includes('尚未开始场次台账'))) failures.push('ledger empty note missing');
  }
  if (page.name === '系统设置') {
    for (const needle of ['快捷键', 'Alt+M', '仅此一项键盘快捷键', '数据位置', '--data-root', 'nai.db', '不读取或显示数据根绝对路径']) {
      if (!(metrics.text || '').includes(needle)) failures.push(`settings block missing: ${needle}`);
    }
  }
  if (page.name === '技能管理') {
    const notes = metrics.notes || [];
    if (hostLabel === 'browser' && !notes.some(n => n.includes('技能运行态仅在桌面宿主可读取'))) failures.push('skills offline note missing');
    if (hostLabel === 'webview2') {
      if (metrics.skillcards !== 7) failures.push(`skill cards ${metrics.skillcards}`);
      if (!notes.some(n => n.includes('停用原因只展示本机状态'))) failures.push('skills note missing');
    }
  }
  if (page.name === '自主直播策略') {
    if (!metrics.trial.bench || !metrics.trial.applied || !metrics.trial.query) failures.push('policy trial bench missing');
    if (hostLabel === 'browser') {
      const notes = metrics.notes || [];
      if (!notes.some(n => n.includes('策略试验台仅在桌面宿主可用'))) failures.push('policy trial offline note missing');
      if (!notes.some(n => n.includes('已应用规则仅在桌面宿主可读取'))) failures.push('applied rules offline note missing');
    }
    if (hostLabel === 'webview2' && metrics.trial.rows < 8) failures.push(`applied rules rows ${metrics.trial.rows}`);
  }
  const unexpected = metrics.banners.filter(b => !(hostLabel === 'browser' && b.text.includes(PREVIEW_BANNER)) && !(hostLabel === 'webview2' && SETUP_BANNERS.some(known => b.text.includes(known))));
  if (unexpected.length) failures.push(`banner: ${unexpected.map(b => b.text).join(' | ')}`);
  const tabRecords = [];
  let tabIndex = 0;
  for (const tab of page.tabs || []) {
    tabIndex += 1;
    await clickTab(cdp, tab.label);
    await sleep(300);
    if (tab.label === '任务分配') {
      const deadline = Date.now() + 4000;
      while (Date.now() < deadline) {
        const ready = await cdp.evaluate(`(() => {
          const text = (document.querySelector('.panel')?.textContent || '').replace(/\\s+/g, ' ');
          return text.includes('任务分配总览') && (text.includes('任务分配仅在桌面宿主') || (text.includes('默认文本模型：') && !text.includes('尚未读取')));
        })()`);
        if (ready) break;
        await sleep(150);
      }
    }
    const tm = await cdp.evaluate(measureExpression);
    const record = {label: tab.label, selected: tm.tabs.some(t => t.text === tab.label && t.selected), cards: tm.cards, overflow: tm.overflow, offOk: null};
    if (!record.selected) failures.push(`tab not selected: ${tab.label}`);
    if (tm.overflow > 0) failures.push(`tab overflow: ${tab.label} ${tm.overflow}px`);
    if (tab.label === '任务分配') {
      const expected = hostLabel === 'browser'
        ? ['任务分配总览', '任务分配仅在桌面宿主可读取本机模型配置', '按用途路由尚未接入']
        : ['任务分配总览', '已汇总 3 项默认配置', '默认文本模型：', '默认语音配置：', '本场肖像：', '按用途路由尚未接入'];
      for (const needle of expected) if (!(tm.text || '').includes(needle)) failures.push(`task routing missing: ${needle}`);
      if (hostLabel === 'webview2' && (tm.text || '').includes('尚未读取')) failures.push('task routing still loading');
      record.routeText = (tm.text || '').slice(0, 320);
    }
    if (tab.off) {
      record.offOk = tm.notes.some(note => note.includes(tab.off));
      record.note = tm.notes.find(note => note.includes(tab.off)) || null;
      if (!record.offOk) failures.push(`placeholder note missing on tab ${tab.label}`);
      const tabShot = await cdp.send('Page.captureScreenshot', {format: 'png'});
      const tabFile = path.join(out, `${tag}-tab${tabIndex}.png`);
      fs.writeFileSync(tabFile, Buffer.from(tabShot.data, 'base64'));
      record.screenshot = path.relative(process.cwd(), tabFile);
    }
    if (tab.selfLink) {
      const clicked = await cdp.evaluate(`(() => {
        const b = [...document.querySelectorAll('.panel .card button')].find(x => x.textContent.trim() === ${JSON.stringify(tab.selfLink)});
        if (!b) return false;
        b.click();
        return true;
      })()`);
      await sleep(300);
      const selected = clicked ? await cdp.evaluate(`(() => { const b = document.querySelector('[role="tab"][aria-selected="true"]'); return b ? b.textContent.trim() : null; })()`) : null;
      record.selfLink = tab.selfLink;
      record.selfLinkOk = selected === tab.selfLink;
      if (!record.selfLinkOk) failures.push(`in-page link ${tab.selfLink} did not switch tab (selected ${JSON.stringify(selected)})`);
    }
    tabRecords.push(record);
  }
  const record = {host: hostLabel, index, page: page.name, rail: page.rail, sub: page.sub, screenshot: path.relative(process.cwd(), file), ...metrics, tabs: tabRecords, failures};
  results.push(record);
  console.log(`[${hostLabel}] ${String(index).padStart(2, '0')} ${page.name}: heading=${page.live ? '(live)' : metrics.heading} cards=${metrics.cards} overflow=${metrics.overflow} occluded=${metrics.occluded.length} banners=${metrics.banners.length} tabs=${tabRecords.length} ${failures.length ? 'FAIL(' + failures.join('; ') + ')' : 'ok'}`);
}

async function runOnCdp(cdp, url, hostLabel, results) {
  await cdp.send('Page.enable');
  await cdp.send('Runtime.enable');
  const exceptions = [];
  cdp.on('Runtime.exceptionThrown', params => exceptions.push(params.exceptionDetails?.text || 'exception'));
  await cdp.send('Emulation.setDeviceMetricsOverride', {width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false});
  if (url) {
    await cdp.send('Page.navigate', {url});
    await sleep(1200);
  } else {
    await sleep(1500);
  }
  await waitForShell(cdp, 30000);
  for (let i = 0; i < PAGES.length; i++) {
    try {
      await inspectPage(cdp, i, PAGES[i], hostLabel, results);
    } catch (error) {
      const message = String(error?.message || error);
      results.push({host: hostLabel, index: i, page: PAGES[i].name, failures: [message]});
      console.log(`[${hostLabel}] ${String(i).padStart(2, '0')} ${PAGES[i].name}: FAIL(${message})`);
    }
  }
  console.log(`[${hostLabel}] runtime exceptions: ${exceptions.length}${exceptions.length ? ' -> ' + exceptions.slice(0, 3).join('; ') : ''}`);
  const guard = hostLabel === 'webview2' ? await runGuardScenario(cdp) : null;
  const ledger = hostLabel === 'webview2' ? await runLedgerScenario(cdp) : null;
  const skills = hostLabel === 'webview2' ? await runSkillsScenario(cdp) : null;
  const trial = hostLabel === 'webview2' ? await runPolicyTrialScenario(cdp) : null;
  const persona = hostLabel === 'webview2' ? await runPersonaTrialScenario(cdp) : null;
  return {exceptions, guard, ledger, skills, trial, persona};
}

async function runBrowser(results) {
  const {server, port: httpPort} = await serveDist(dist);
  const port = await freePort();
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'nai-v561-pages-'));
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
      const {exceptions, guard, ledger, skills, trial, persona} = await runOnCdp(cdp, `http://127.0.0.1:${httpPort}/v561-voice.html`, 'browser', results);
      const modalMute = await cdp.evaluate(`(async () => {
        const guide = document.querySelector('.headtools .demoLabel');
        if (!guide) return {opened: false, triggered: false, modalKept: false};
        guide.click();
        await new Promise(r => setTimeout(r, 300));
        const opened = !!document.querySelector('.modal-layer');
        window.dispatchEvent(new KeyboardEvent('keydown', {key: 'm', code: 'KeyM', altKey: true, bubbles: true, cancelable: true}));
        await new Promise(r => setTimeout(r, 350));
        const triggered = [...document.querySelectorAll('[role="alert"]')].some(el => {
          const text = el.textContent || '';
          return text.includes('静音') && text.includes('未收到');
        });
        const modalKept = !!document.querySelector('.modal-layer');
        const close = document.querySelector('.modal-close');
        if (close) close.click();
        return {opened, triggered, modalKept};
      })()`);
      const modalMuteOk = modalMute.opened && modalMute.triggered && modalMute.modalKept;
      console.log(`[browser] Alt+M with modal open: ${modalMuteOk ? 'ok' : 'FAIL'} ${JSON.stringify(modalMute)}`);
      return {host: 'browser', status: modalMuteOk && (!guard || guard.ok) && (!trial || trial.ok) && (!persona || persona.ok) ? 'completed' : 'failed', browserVersion: version, exceptions, modalMute, guard, ledger, skills, trial, persona};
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
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'nai-v561-pages-wv-'));
  const dataRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'nai-v561-pages-data-'));
  const extraArgs = (process.env.NAI_V561_WEBVIEW2_EXTRA_ARGS || '').trim();
  const child = spawn(exe, ['--data-root', dataRoot], {
    stdio: 'ignore',
    env: {
      ...process.env,
      LOCALAPPDATA: profile,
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
      const {exceptions, guard, ledger, skills, trial, persona} = await runOnCdp(cdp, null, 'webview2', results);
      return {host: 'webview2', status: !exit && (!guard || guard.ok) && (!ledger || ledger.ok) && (!skills || skills.ok) && (!trial || trial.ok) && (!persona || persona.ok) ? 'completed' : 'failed', browserVersion: version, exceptions, targetUrl: target.url, guard, ledger, skills, trial, persona};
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
    try {
      fs.rmSync(profile, {recursive: true, force: true});
    } catch {}
    try {
      fs.rmSync(dataRoot, {recursive: true, force: true});
    } catch {}
  }
}

fs.mkdirSync(out, {recursive: true});
const results = [];
const hosts = [];
if (host === 'browser' || host === 'both') hosts.push(await runBrowser(results));
if (host === 'webview2' || host === 'both') hosts.push(await runWebView2(results));
const summary = {generatedAt: new Date().toISOString(), dist, exe, pages: PAGES.map(p => p.name), hosts, results};
fs.writeFileSync(jsonOut, JSON.stringify(summary, null, 2));
console.log(`results: ${jsonOut}`);
const failed = hosts.some(h => h.status !== 'completed') || results.some(r => (r.failures || []).length) || hosts.some(h => (h.exceptions || []).length) || hosts.some(h => h.guard && !h.guard.ok) || hosts.some(h => h.ledger && !h.ledger.ok) || hosts.some(h => h.skills && !h.skills.ok) || hosts.some(h => h.trial && !h.trial.ok) || hosts.some(h => h.persona && !h.persona.ok);
console.log(`pages: ${results.filter(r => !(r.failures || []).length).length}/${results.length} clean; hosts=${hosts.map(h => h.host + ':' + h.status).join(',')}`);
process.exitCode = failed ? 1 : 0;

