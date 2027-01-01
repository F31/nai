#!/usr/bin/env node
// 工作台架构守卫：命令面单一真源、稳定命名、域 crate 边界、旧壳退役（规划阶段 0–3）。
//
// 为什么是一个 Node 脚本：命令注册面（Rust 的 `generate_handler!` 与 `build.rs` manifest）、
// 权限授予面（Tauri 权限 TOML）与前端调用面（TS 字符串）分属三种语言。只有把它们放进同一份
// 判据，「UI 调用 ⊆ 已注册 = 已授权」才可能有一条可复核的答案；此前三处各有手工清单，
// 已经漂移出 23 条不存在的旧命令和 5 条没有命令的授权。
//
// 判据分七组：
// 1. command surface：`invoke_handler`、`build.rs` manifest、权限授予、前端命令字面量；
// 2. naming：阶段 3 起所有命令不得带 `v561_` 等版本前缀；
// 3. boundary：域 crate（`nai-workbench-host`、`nai-studio`）与装配编排层
//    `nai-composer` 不得出现 Tauri / rusqlite / 桌面依赖；
// 4. retired：阶段 1 删除的旧壳、旧界面、旧权限与旧测试不得回归；
// 5. preserved：ADR 0212 历史面之外的路径与代码内容不得出现 `v561`——锚点不得误删、
//    稳定契约面不得出现历史标识；过渡期以保留清单逐项清空（只减不增）；
// 6. unsafe：ADR 0214 的唯一 `unsafe` 叶子适配器之外，任何 Rust 源码与清单不得出现
//    `unsafe` 或放宽 `unsafe_code`；
// 7. interpreter：引擎、桌面与领域库的生产代码不得命名解释器（`python`/`.py`），
//    后端入口只能经 `BackendSpec` 与描述符声明；测试项与 worker 环境变量除外。
//
// 所有解析函数都是纯函数（输入源码文本），可被 `tests/v561/workbench-architecture.test.cjs`
// 以合成夹具单独验证；`checkRepository` 只负责读取真实仓库并汇总错误。

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CATALOG_PATH, catalogCommands, loadCatalog, permissionsDrift, validateCatalog } from './workbench-commands.mjs';
export { validateCatalog };

/** 禁止在命令名中复现历史版本前缀（ADR 0211）。 */
export const FORBIDDEN_COMMAND_PREFIXES = ['v561_'];

/** 域 crate 的 Cargo.toml 中禁止出现的依赖名（版本前缀或具体实现层）。 */
export const FORBIDDEN_DOMAIN_DEPS = ['tauri', 'rusqlite', 'nai-foundation-sqlite', 'nai-workbench-desktop'];

/** 域 crate 源码中禁止出现的实现层引用（剥注释后匹配）。 */
export const FORBIDDEN_DOMAIN_CODE = [/\btauri::/, /\brusqlite\b/, /\bnai_foundation_sqlite\b/];

/** ADR 0213：领域库不得反向依赖进程宿主；由宿主实现领域端口并注入。 */
export const FORBIDDEN_STUDIO_HOST_DEP = 'nai-workbench-host';
export const FORBIDDEN_STUDIO_HOST_CODE = /\bnai_workbench_host\b/;

/** 域 crate 路径（阶段 4 之前只有 host 存在；缺失时跳过但记入 summary）。 */
export const DOMAIN_CRATES = ['crates/nai-workbench-host', 'crates/nai-studio'];

/** ADR 0215：装配编排层 `nai-composer`，与域 crate 同样不得依赖 Tauri / SQLite / 桌面壳。 */
export const COMPOSER_CRATE = 'crates/nai-composer';

/**
 * ADR 0227（S2 依赖倒置收口）：桌面壳不得直连底层适配器 crate。
 * 依赖方向收敛为 `desktop -> composer/host/studio`；其中 nai_avatar_2d 与
 * nai_plugin_sdk 已随退役批次删除，保留在禁令里防止改名回归。
 */
export const DESKTOP_FORBIDDEN_ADAPTER_CODE = [
  /\bnai_audio_cpal\b/,
  /\bnai_llm_openai\b/,
  /\bnai_foundation_sqlite\b/,
  /\bnai_avatar_2d\b/,
  /\bnai_plugin_sdk\b/,
];

/**
 * 显式例外清单（S2 起只减不增）：迁移完成的文件必须从清单摘除，
 * 守卫会在例外文件不再含违规引用时报错，防止清单腐化。
 */
export const DESKTOP_ADAPTER_EXCEPTIONS = [
  'apps/workbench-desktop/src/bin/chat/mod.rs',
  'apps/workbench-desktop/src/bin/commands/runtime.rs',
  'apps/workbench-desktop/src/bin/faq/semantic.rs',
  'apps/workbench-desktop/src/bin/faq_catalog.rs',
  'apps/workbench-desktop/src/bin/setup.rs',
  'apps/workbench-desktop/src/bin/tts_settings/mod.rs',
  'apps/workbench-desktop/src/bin/video_library/mod.rs',
  'apps/workbench-desktop/src/bin/visual_settings/mod.rs',
  'apps/workbench-desktop/src/bin/voice_library/mod.rs',
  'apps/workbench-desktop/src/bin/workbench.rs',
];

export const DESKTOP_ADAPTER_PREFIX = 'apps/workbench-desktop/src/';

/** 阶段 1 删除的旧壳/旧界面/旧权限/旧测试。它们不得再出现在仓库里。 */
export const RETIRED_PATHS = [
  'apps/workbench-desktop/src/main.rs',
  'apps/workbench-desktop/src/avatar.rs',
  'apps/workbench-desktop/src/avatar_preview.rs',
  'apps/workbench-desktop/src/human.rs',
  'apps/workbench-desktop/src/obs.rs',
  'apps/workbench-desktop/index.html',
  'apps/workbench-desktop/vite.config.mjs',
  'apps/workbench-desktop/tauri.conf.json',
  'apps/workbench-desktop/tsconfig.v561-voice.json',
  'apps/workbench-desktop/capabilities/default.json',
  'apps/workbench-desktop/permissions/bootstrap.toml',
  'apps/workbench-desktop/permissions/preparation.toml',
  'apps/workbench-desktop/permissions/private-audio.toml',
  'apps/workbench-desktop/permissions/public-output.toml',
  'apps/workbench-desktop/permissions/human-microphone.toml',
  'apps/workbench-desktop/permissions/avatar-preparation.toml',
  'apps/workbench-desktop/tests/layout.test.mjs',
  'scripts/serve-preparation-test.mjs',
  'apps/workbench-desktop/v561-voice',
  'apps/workbench-desktop/v561-voice.html',
  'apps/workbench-desktop/capabilities/v561-voice.json',
  'apps/workbench-desktop/permissions/v561-voice.toml',
  'apps/workbench-desktop/ui/v561-voice.tsx',
  'apps/workbench-desktop/ui/v561-voice.css',
  'apps/workbench-desktop/vite.v561-voice.config.mjs',
  'apps/workbench-desktop/src/bin/v561_voice_workbench.rs',
  'scripts/build-v561-voice.mjs',
  'scripts/check-v561-pages.mjs',
  'scripts/check-v561-viewports.mjs',
  // ADR 0213：零调用诊断 bin 与重复 output-keeper 退役，不得回归。
  'apps/output-keeper',
  'apps/workbench-engine/src/bin/task_control.rs',
  'apps/workbench-engine/src/bin/av_clock_bridge.rs',
  'apps/workbench-engine/src/bin/cosyvoice_stream.rs',
  'apps/workbench-engine/src/bin/tts_probe.rs',
  'apps/workbench-engine/src/bin/avatar_probe.rs',
  'apps/workbench-engine/src/bin/av_source_probe.rs',
  'apps/workbench-engine/src/bin/avatar_preview.rs',
  'apps/workbench-engine/src/bin/external_audio_fault_probe.rs',
  'apps/workbench-engine/src/bin/stream_av_probe.rs',
  'crates/nai-media-core/src/bin/nai-shared-receiver.rs',
  // 旧 clip 预览栈、character 2D 资产链与视频时钟已无消费者，不得回归。
  'apps/workbench-engine/src/avatar/preview.rs',
  'apps/workbench-engine/src/avatar/batch.rs',
  'apps/workbench-engine/src/avatar/frame_feed.rs',
  'apps/workbench-engine/src/avatar/input.rs',
  'apps/workbench-engine/src/live/task_control.rs',
  'crates/nai-media-core/src/character_host.rs',
  'crates/nai-media-core/src/character_license.rs',
  'crates/nai-media-core/src/character_workbench.rs',
  'crates/nai-media-core/src/video_clock.rs',
  'crates/nai-contracts/src/character.rs',
];

/** 旧界面根目录下仅允许保留的条目；其余旧模块视为已删除。 */
export const ALLOWED_UI_ROOT = ['night', 'workbench.tsx', 'workbench.css'];

/** 历史面：只读，允许保留版本/历史代号（ADR 0212）。 */
export const HISTORICAL_V561_PREFIXES = ['docs/', 'openspec/', 'tests/legacy/'];

/** 必须存在的锚点：去版本化后这些文件承担运行身份、SQLite 接口与验收基线。 */
export const REQUIRED_ANCHORS = [
  'tests/acceptance/registry.yaml',
  'adapters/storage-sqlite/src/workbench_store.rs',
  'scripts/check-acceptance-registry.mjs',
  'apps/workbench-engine/src/live/control.rs',
  'adapters/audio-cpal/src/device_clock.rs',
  'apps/public-output-keeper/src/stream_audio_output.rs',
];

/**
 * 代码面内容检查的例外（ADR 0212）：
 * - 本脚本自身（禁用前缀 `v561_`、退役路径清单与历史面前缀需要字面量）；
 * - 架构守卫的自测（负向夹具证明版本前缀命令会被拒绝）；
 * - 验收基线备注（历史报告路径与旧目录说明，属验收身份；ACC 编号前缀已在判据中豁免）；
 * - 历史 OpenSpec change 名清单（contracts 元门控核对真实归档目录）；
 * - UI 模型负向断言（禁止版本命令前缀渗入前端纯函数模块）。
 */
export const V561_CONTENT_EXCEPTIONS = [
  'scripts/check-workbench-architecture.mjs',
  'tests/acceptance/workbench-architecture.test.cjs',
  'tests/acceptance/registry.yaml',
  'scripts/contracts/archived-proposal.mjs',
  'scripts/contracts/spec-merge.mjs',
  'scripts/contracts/test-reachability.mjs',
  'tests/acceptance/device-level-ui.test.cjs',
  'tests/acceptance/gift-trial-ui.test.cjs',
  'tests/acceptance/persona-trial-ui.test.cjs',
  'tests/acceptance/task-routing-settings-ui.test.cjs',
];

/** 验收基线编号前缀：`ACC-V561-*` 是 34 项 ACC 的稳定身份，不随代码去版本改名。 */
export const BASELINE_ACC_PREFIX = 'ACC-V561-';

/**
 * `V5.6.1` 稳定身份与握手契约的显式例外（代码面去版本化收口后保留）：
 * - 验收 registry baseline 与对应的强校验、基线采样器输出；
 * - OBS 录制握手所用的窗口标题（与对应测试三处逐字一致）；
 * - 归档提案 `sinceBaseline` 元数据、历史证据/契约清单文本；
 * - 运行时诊断 baseline 字段与 UI 基线提示文案。
 * 清单之外的代码面文件不得再保留点号旧版本自称。
 */
export const VERSION_IDENTITY_EXCEPTIONS = [
  'apps/public-output-keeper/src/bin/nai-av-diagnostic.rs',
  'apps/workbench-desktop/src/bin/setup.rs',
  'apps/workbench-desktop/ui/night/shell.tsx',
  'crates/nai-runtime-core/src/dependency_probe.rs',
  'scripts/start-workbench-isolated-recording.ps1',
  'scripts/workbench-baseline.ps1',
  'scripts/check-acceptance-registry.mjs',
  'tests/acceptance/obs-recording-handshake.test.ps1',
  'tests/contracts/archived-evidence.test.mjs',
  'tests/contracts/schema.test.mjs',
  'tests/contracts/workbench-ci.test.mjs',
  'schemas/tests/acceptance-registry.schema.json',
  '.github/workflows/foundation.yml',
];

/** 代码面内容检查的旧版本字面量：连写前缀与点号基线自称一并拦截。 */
export const CODE_VERSION_LITERAL = /v561|v5\.6\.1/i;

/** 参与内容检查的代码/配置扩展名（历史文本与二进制不在此列）。 */
export const CODE_EXTENSIONS = [
  '.rs', '.ts', '.tsx', '.mjs', '.cjs', '.js', '.py', '.toml', '.json',
  '.yaml', '.yml', '.ps1', '.lua', '.sh', '.cpp', '.h',
];

/** 代码面内容负载：由调用方提供 `[{path, text}]`，纯函数便于合成测试。 */
export function codeSurfaceErrors({ trackedPaths, exists, contents = [] }) {
  const errors = [];
  for (const anchor of REQUIRED_ANCHORS) {
    if (!exists(anchor)) errors.push(`锚点：去版本化必保留文件缺失 ${anchor}`);
  }
  for (const raw of trackedPaths) {
    const file = String(raw).replaceAll('\\', '/');
    if (!/v561/i.test(file)) continue;
    if (HISTORICAL_V561_PREFIXES.some(prefix => file.startsWith(prefix))) continue;
    errors.push(`代码面：历史面之外不得保留 v561 路径 ${file}`);
  }
  for (const { path: file, text } of contents) {
    if (!CODE_VERSION_LITERAL.test(text.replaceAll(BASELINE_ACC_PREFIX, ''))) continue;
    if (HISTORICAL_V561_PREFIXES.some(prefix => file.startsWith(prefix))) continue;
    if (V561_CONTENT_EXCEPTIONS.includes(file)) continue;
    if (VERSION_IDENTITY_EXCEPTIONS.includes(file)) continue;
    errors.push(`代码面：历史面之外不得保留 v561 字面量或 V5.6.1 身份自称 ${file}`);
  }
  return errors;
}

/** 剥掉 JS/TS 的 `//` 与 `/* *\/` 注释，保留字符串字面量内部（`http://` 不是注释）。 */
export function stripComments(text) {
  let out = '';
  let state = 'code';
  for (let i = 0; i < text.length; i += 1) {
    const c = text[i];
    const n = text[i + 1];
    if (state === 'code') {
      if (c === '/' && n === '/') {
        state = 'line';
        i += 1;
        continue;
      }
      if (c === '/' && n === '*') {
        state = 'block';
        i += 1;
        continue;
      }
      if (c === '"' || c === "'" || c === '`') {
        state = c;
      }
      out += c;
      continue;
    }
    if (state === 'line') {
      if (c === '\n') {
        state = 'code';
        out += c;
      }
      continue;
    }
    if (state === 'block') {
      if (c === '*' && n === '/') {
        state = 'code';
        i += 1;
      } else if (c === '\n') {
        out += c;
      }
      continue;
    }
    if (c === '\\') {
      out += c + (n ?? '');
      i += 1;
      continue;
    }
    out += c;
    if (c === state) state = 'code';
  }
  return out;
}

/** 解析 `invoke_handler(tauri::generate_handler![...])` 中的命令名。 */
export function parseRegisteredCommands(source) {
  const match = source.match(/invoke_handler\(\s*tauri::generate_handler!\[([\s\S]*?)\]\s*\)/);
  if (!match) return [];
  return [...new Set([...match[1].matchAll(/[A-Za-z_][A-Za-z0-9_]*/g)].map(m => m[0]))];
}

/** `build.rs` 必须从命令目录派生 manifest，而不是再抄一份命令清单。 */
export function buildManifestWiringErrors(source) {
  const errors = [];
  if (!source.includes('schemas/workbench/commands.json')) {
    errors.push('命令目录：build.rs 未读取 schemas/workbench/commands.json');
  }
  if (!source.includes('cargo:rerun-if-changed=../../schemas/workbench/commands.json')) {
    errors.push('命令目录：build.rs 缺少对 schemas/workbench/commands.json 的 rerun-if-changed');
  }
  if (/AppManifest::new\(\)\s*\.commands\(\s*&?\s*\[/.test(source)) {
    errors.push('命令目录：build.rs 不得硬编码 manifest 命令清单，必须从命令目录派生');
  }
  if (!/AppManifest::new\(\)[\s\S]{0,120}?\.commands\(\s*[A-Za-z_]/.test(source)) {
    errors.push('命令目录：build.rs 缺少从变量派生 AppManifest::commands 的调用');
  }
  return errors;
}

/** 解析权限 TOML 中所有 `commands.allow = [...]` 的并集（`sources` 为 `[{path, text}]`）。 */
export function parseGrantedCommands(sources) {
  const out = new Set();
  for (const { text } of sources) {
    for (const match of text.matchAll(/commands\.allow\s*=\s*\[([\s\S]*?)\]/g)) {
      for (const name of match[1].matchAll(/"([^"]+)"/g)) out.add(name[1]);
    }
  }
  return [...out];
}

/** 逐文件收集前端可能调用的命令名，返回 `{命令名: [相对路径...]}`。 */
export function collectUiCommandsByFile(sources, knownCommands = []) {
  const known = new Set(knownCommands);
  const out = new Map();
  for (const { path: file, text } of sources) {
    const code = stripComments(text);
    const found = new Set();
    for (const m of code.matchAll(/\binvoke\s*(?:<[^>]*>)?\s*\(\s*['"`]([a-z][a-z0-9_]*)['"`]/g)) found.add(m[1]);
    for (const m of code.matchAll(/\bcommand\s*:\s*['"`]([a-z][a-z0-9_]*)['"`]/g)) found.add(m[1]);
    // 命令名经 `act` / `read` / `readOne` 或跨行 `invoke` 传参；按目录收窄，
    // 避免把技能键、图标名等普通字符串当成命令。
    for (const call of code.matchAll(/\b(?:invoke|act|read|readOne)\s*(?:<[^>]*>)?\s*\(([^()]*)\)/g)) {
      for (const m of call[1].matchAll(/['"`]([a-z][a-z0-9_]*)['"`]/g)) {
        if (known.has(m[1])) found.add(m[1]);
      }
    }
    for (const name of found) {
      if (!out.has(name)) out.set(name, []);
      out.get(name).push(file);
    }
  }
  return Object.fromEntries([...out.entries()].map(([name, files]) => [name, [...new Set(files)].sort()]));
}

/**
 * 收集前端可能调用的命令名。
 * - `invoke(...)` 的第一个字符串参数；
 * - `command: '<name>'` 字段（数据表声明）；
 * - `act` / `read` / `readOne` 等调用实参中命中目录的命令字面量。
 */
export function collectUiCommands(sources, knownCommands = []) {
  return Object.keys(collectUiCommandsByFile(sources, knownCommands)).sort();
}

function difference(a, b) {
  const other = new Set(b);
  return [...new Set(a)].filter(x => !other.has(x)).sort();
}

/** 命令面四方一致性：UI 调用 ⊆ 已注册 = manifest = 已授权。 */
export function commandSurfaceErrors({ ui, registered, manifest, granted }) {
  const errors = [];
  const reg = new Set(registered);
  if (reg.size === 0) errors.push('命令面：未解析到任何已注册命令（invoke_handler 缺失或为空）');
  if (manifest.length === 0) errors.push('命令面：未解析到 build.rs manifest 命令清单');
  if (granted.length === 0) errors.push('命令面：未解析到任何权限授予的命令');
  const uiExtra = difference(ui, registered);
  if (uiExtra.length) errors.push(`命令面：前端调用了未注册命令 ${uiExtra.join(', ')}`);
  const manifestMissing = difference(registered, manifest);
  if (manifestMissing.length) errors.push(`命令面：build.rs manifest 缺少 ${manifestMissing.join(', ')}`);
  const manifestExtra = difference(manifest, registered);
  if (manifestExtra.length) errors.push(`命令面：build.rs manifest 多出未注册命令 ${manifestExtra.join(', ')}`);
  const grantedMissing = difference(registered, granted);
  if (grantedMissing.length) errors.push(`命令面：权限未授予 ${grantedMissing.join(', ')}`);
  const grantedExtra = difference(granted, registered);
  if (grantedExtra.length) errors.push(`命令面：权限授予了不存在的命令 ${grantedExtra.join(', ')}`);
  return errors;
}

/** 命令目录对照：目录即唯一真源，注册面、权限授予面与前端调用面都必须落在目录内。 */
export function commandCatalogErrors({ catalog, registered, granted, ui }) {
  const errors = validateCatalog(catalog);
  const names = catalogCommands(catalog);
  const nameSet = new Set(names);
  const reg = new Set(registered);
  const missingFromCatalog = [...reg].filter(name => !nameSet.has(name)).sort();
  if (missingFromCatalog.length) errors.push(`命令目录：已注册但未登记的命令 ${missingFromCatalog.join(', ')}`);
  const notRegistered = names.filter(name => !reg.has(name));
  if (notRegistered.length) errors.push(`命令目录：已登记但未在 invoke_handler 注册的命令 ${notRegistered.join(', ')}`);
  const notGranted = names.filter(name => !new Set(granted).has(name));
  if (notGranted.length) errors.push(`命令目录：目录命令未获权限授予 ${notGranted.join(', ')}`);
  const ghostGrant = [...new Set(granted)].filter(name => !nameSet.has(name)).sort();
  if (ghostGrant.length) errors.push(`命令目录：权限授予了目录外命令 ${ghostGrant.join(', ')}`);
  const uiGhost = [...new Set(ui)].filter(name => !nameSet.has(name)).sort();
  if (uiGhost.length) errors.push(`命令目录：前端调用了目录外命令 ${uiGhost.join(', ')}`);
  return errors;
}

/** 命令目录声明的 UI 入口必须与实际调用文件逐一相符（`live_config` 这类间接命令应为空）。 */
export function uiDeclarationErrors({ catalog, uiByCommand }) {
  const errors = [];
  for (const command of catalog.commands ?? []) {
    const declared = [...new Set(command.ui ?? [])].sort();
    const actual = [...new Set(uiByCommand[command.name] ?? [])].sort();
    if (declared.join('\n') === actual.join('\n')) continue;
    const missing = actual.filter(file => !declared.includes(file));
    const extra = declared.filter(file => !actual.includes(file));
    errors.push(`命令目录：${command.name} 的 ui 入口与前端调用不符（遗漏 ${missing.join(', ') || '无'}；多出 ${extra.join(', ') || '无'}）`);
  }
  return errors;
}

/** api.ts 的 COMMANDS 常量表必须与命令目录一一对应（UI 命令名单一真源）。 */
export function apiCommandErrors(apiSource, catalog) {
  const errors = [];
  const match = apiSource.match(/export const COMMANDS\s*=\s*\{([\s\S]*?)\}\s*as const;/);
  if (!match) return ['命令目录：api.ts 缺少 COMMANDS 命令常量表'];
  const keys = [...match[1].matchAll(/^\s*([a-z][a-z0-9_]*)\s*:/gm)].map(m => m[1]);
  const expected = catalogCommands(catalog).sort();
  const actual = [...new Set(keys)].sort();
  const missing = expected.filter(name => !actual.includes(name));
  const extra = actual.filter(name => !expected.includes(name));
  if (missing.length) errors.push(`命令目录：api.ts COMMANDS 缺少 ${missing.join(', ')}`);
  if (extra.length) errors.push(`命令目录：api.ts COMMANDS 多出目录外命令 ${extra.join(', ')}`);
  return errors;
}

/** 稳定命名：命令名不得带历史版本前缀（阶段 3 起为硬约束）。 */
export function namingErrors(registered) {
  const errors = [];
  for (const name of registered) {
    for (const prefix of FORBIDDEN_COMMAND_PREFIXES) {
      if (name.startsWith(prefix)) {
        errors.push(`命名：命令 ${name} 不得使用版本前缀 ${prefix}（使用稳定域名词）`);
      }
    }
  }
  return errors;
}

/** 从 Cargo.toml 解析 `[dependencies]` / `[dev-dependencies]` / `[build-dependencies]` 的键名。 */
export function parseCargoDependencyNames(toml) {
  const names = new Set();
  let section = '';
  for (const rawLine of toml.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#')) continue;
    const header = line.match(/^\[([^\]]+)\]$/);
    if (header) {
      section = header[1].trim();
      continue;
    }
    if (!/(^|\.)(dev-|build-)?dependencies$/.test(section)) continue;
    const dep = line.match(/^([A-Za-z0-9_-]+)\s*(=|\.)/);
    if (dep) names.add(dep[1]);
  }
  return [...names];
}

/** 域 crate 边界：禁止 Tauri / SQLite / 桌面依赖与实现层引用；领域库另禁反向依赖宿主。 */
export function boundaryErrors({ crate, cargoToml, sources }) {
  const errors = [];
  const forbiddenDeps = crate === 'crates/nai-studio'
    ? [...FORBIDDEN_DOMAIN_DEPS, FORBIDDEN_STUDIO_HOST_DEP]
    : FORBIDDEN_DOMAIN_DEPS;
  const forbiddenCode = crate === 'crates/nai-studio'
    ? [...FORBIDDEN_DOMAIN_CODE, FORBIDDEN_STUDIO_HOST_CODE]
    : FORBIDDEN_DOMAIN_CODE;
  const deps = parseCargoDependencyNames(cargoToml).filter(name => forbiddenDeps.includes(name));
  for (const dep of deps) errors.push(`边界：域 crate ${crate} 不得依赖 ${dep}`);
  for (const { path: file, text } of sources) {
    const code = stripComments(text);
    for (const pattern of forbiddenCode) {
      if (pattern.test(code)) errors.push(`边界：${file} 出现禁止的实现层引用 ${pattern}`);
    }
  }
  return errors;
}

/**
 * ADR 0227（S2）：桌面壳源码不得直连底层适配器 crate；例外清单只减不增，
 * 例外文件不再含违规引用时必须摘除。
 */
export function desktopAdapterErrors({ sources }) {
  const errors = [];
  for (const { path: file, text } of sources) {
    if (!file.startsWith(DESKTOP_ADAPTER_PREFIX)) continue;
    if (DESKTOP_ADAPTER_EXCEPTIONS.includes(file)) continue;
    const code = stripComments(text);
    for (const pattern of DESKTOP_FORBIDDEN_ADAPTER_CODE) {
      if (pattern.test(code)) {
        errors.push(`边界：桌面壳 ${file} 不得直连底层适配器 ${pattern}（S2，例外清单只减不增）`);
      }
    }
  }
  for (const file of DESKTOP_ADAPTER_EXCEPTIONS) {
    const entry = sources.find(source => source.path === file);
    if (entry && !DESKTOP_FORBIDDEN_ADAPTER_CODE.some(pattern => pattern.test(stripComments(entry.text)))) {
      errors.push(`边界：桌面壳例外 ${file} 已无底层适配器引用，请从 DESKTOP_ADAPTER_EXCEPTIONS 摘除`);
    }
  }
  return errors;
}

/** 旧壳退役守卫：被删除的旧路径与旧界面模块不得回归。 */
export function retiredSurfaceErrors({ exists, uiRootEntries }) {
  const errors = [];
  for (const file of RETIRED_PATHS) {
    if (exists(file)) errors.push(`退役面：旧文件回归 ${file}`);
  }
  if (uiRootEntries) {
    const unexpected = [...uiRootEntries].filter(name => !ALLOWED_UI_ROOT.includes(name)).sort();
    if (unexpected.length) errors.push(`退役面：旧界面根目录出现未登记条目 ${unexpected.join(', ')}`);
  }
  return errors;
}

function splitTopLevelArgs(text) {
  const args = [];
  let depth = 0;
  let quote = '';
  let current = '';
  for (const ch of text) {
    if (quote) {
      current += ch;
      if (ch === quote) quote = '';
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
      current += ch;
      continue;
    }
    if (ch === '(' || ch === '[' || ch === '{') depth += 1;
    if (ch === ')' || ch === ']' || ch === '}') depth -= 1;
    if (ch === ',' && depth === 0) {
      args.push(current.trim());
      current = '';
      continue;
    }
    current += ch;
  }
  if (current.trim()) args.push(current.trim());
  return args;
}

/**
 * 真实宿主脚本与共享 harness 的签名漂移守卫：`waitForTarget` 的旧两参数调用
 * `(port, ms)` 会把 `accept` 当成超时值，`timeoutMs` 为 `undefined`，在 1 秒内
 * 以空 `DevTools target not available` 失败。多行调用不在此守卫覆盖范围内。
 */
export function harnessCallErrors(sources) {
  const errors = [];
  for (const { path: file, text } of sources) {
    const lines = text.split(/\r?\n/);
    lines.forEach((line, index) => {
      if (/^\s*(\/\/|\*)/.test(line)) return;
      const pattern = /\bwaitForTarget\(/g;
      let match;
      while ((match = pattern.exec(line)) !== null) {
        const open = match.index + match[0].length;
        let depth = 1;
        let end = open;
        while (end < line.length && depth > 0) {
          if (line[end] === '(') depth += 1;
          else if (line[end] === ')') depth -= 1;
          end += 1;
        }
        if (depth !== 0) continue;
        const args = splitTopLevelArgs(line.slice(open, end - 1));
        if (args.length < 3 || !/(=>|function\b)/.test(args[1])) {
          errors.push(`${file}:${index + 1} waitForTarget 期望 (port, accept, timeoutMs)：收到 ${args.length} 个参数`);
        }
      }
    });
  }
  return errors;
}

/** ADR 0214：全仓唯一允许 `unsafe` 的叶子适配器路径前缀。 */
export const UNSAFE_ALLOWED_PREFIXES = ['adapters/shared-memory/'];

/** 生产代码不得命名解释器的路径前缀（测试项由 `withoutRustTestItems` 剔除）。 */
export const INTERPRETER_FREE_PREFIXES = [
  'apps/workbench-engine/src/',
  'apps/workbench-desktop/src/',
  'crates/nai-studio/src/',
  'crates/nai-workbench-host/src/',
  'crates/nai-composer/src/',
];

/** 隔离 worker 仍是 Python 进程期间的显式保留记号：契约包目录名（R2 去 Python 后移除）。 */
export const INTERPRETER_ALLOWANCES = ['packages/contracts-python/src/generated'];

/** 独立解释器记号与 Python 脚本路径字面量；worker 环境变量（PYTHONPATH 等）不匹配。 */
export const INTERPRETER_NAME = /\bpython(?:3)?(?:\.exe)?\b/i;
export const PYTHON_PATH_LITERAL = /\.py\b/;

/**
 * 同长度 Rust 掩码：注释（含嵌套块注释）恒被抹空；字符串/字符字面量与原始字符串在
 * `blankStrings` 为真时一并抹空，否则保留内容——前者用于词法判据（只看代码 token），
 * 后者用于内容判据（要抓到 `"python.exe"` 这类字符串字面量）。
 */
export function rustMask(text, blankStrings = true) {
  const out = text.split('');
  const n = text.length;
  const blank = (from, to) => {
    for (let k = from; k < to && k < n; k += 1) if (out[k] !== '\n') out[k] = ' ';
  };
  const isIdent = ch => /[A-Za-z0-9_]/.test(ch ?? '');
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (c === '/' && text[i + 1] === '/') {
      let j = i + 2;
      while (j < n && text[j] !== '\n') j += 1;
      blank(i, j);
      i = j;
      continue;
    }
    if (c === '/' && text[i + 1] === '*') {
      let depth = 1;
      let j = i + 2;
      while (j < n && depth > 0) {
        if (text[j] === '/' && text[j + 1] === '*') {
          depth += 1;
          j += 2;
        } else if (text[j] === '*' && text[j + 1] === '/') {
          depth -= 1;
          j += 2;
        } else {
          j += 1;
        }
      }
      blank(i, j);
      i = j;
      continue;
    }
    if ((c === 'r' || (c === 'b' && text[i + 1] === 'r')) && !isIdent(text[i - 1])) {
      const raw = /^(?:br|r)(#*)"/.exec(text.slice(i, i + 64));
      if (raw) {
        const closing = '"' + raw[1];
        const body = i + raw[0].length;
        const found = text.indexOf(closing, body);
        const end = found === -1 ? n : found + closing.length;
        if (blankStrings) blank(i, end);
        i = end;
        continue;
      }
    }
    if (c === '"') {
      let j = i + 1;
      while (j < n) {
        if (text[j] === '\\') {
          j += 2;
          continue;
        }
        if (text[j] === '"') {
          j += 1;
          break;
        }
        j += 1;
      }
      if (blankStrings) blank(i, j);
      i = j;
      continue;
    }
    if (c === "'") {
      // 字符字面量（'\n'、'a'）抹空；生命周期（'a）原样保留。
      if (text[i + 1] === '\\') {
        let j = i + 2;
        while (j < n && text[j] !== "'") j += 1;
        if (blankStrings) blank(i, j + 1);
        i = j + 1;
        continue;
      }
      if (text[i + 2] === "'") {
        if (blankStrings) blank(i, i + 3);
        i += 3;
        continue;
      }
    }
    i += 1;
  }
  return out.join('');
}

/** 删除 `#[cfg(test)]` 修饰的项（测试模块/函数），保留生产代码。 */
export function withoutRustTestItems(text) {
  const mask = rustMask(text, true);
  let out = '';
  let cursor = 0;
  let search = 0;
  for (;;) {
    const at = mask.indexOf('#[cfg(test)]', search);
    if (at === -1) break;
    let k = at + '#[cfg(test)]'.length;
    while (k < mask.length && /\s/.test(mask[k])) k += 1;
    while (mask.startsWith('#[', k)) {
      const close = mask.indexOf(']', k);
      if (close === -1) break;
      k = close + 1;
      while (k < mask.length && /\s/.test(mask[k])) k += 1;
    }
    let end;
    if (mask[k] === ';') {
      end = k + 1;
    } else {
      let depth = 0;
      end = -1;
      for (let j = k; j < mask.length; j += 1) {
        if (mask[j] === '{') depth += 1;
        else if (mask[j] === '}') {
          depth -= 1;
          if (depth === 0) {
            end = j + 1;
            break;
          }
        }
      }
      if (end === -1) break;
    }
    out += text.slice(cursor, at);
    cursor = end;
    search = end;
  }
  return out + text.slice(cursor);
}

/** ADR 0214：`unsafe` 关键字与 `unsafe_code` 放宽只允许出现在叶子适配器。 */
export function unsafeErrors(sources) {
  const errors = [];
  const allowed = UNSAFE_ALLOWED_PREFIXES.join('、');
  for (const { path: file, text } of sources) {
    if (UNSAFE_ALLOWED_PREFIXES.some(prefix => file.startsWith(prefix))) continue;
    const code = rustMask(text, true);
    if (/\bunsafe\b/.test(code)) {
      errors.push(`unsafe：${file} 出现 unsafe 关键字，仅 ${allowed} 允许（ADR 0214）`);
    } else if (/\bunsafe_code\b/.test(code)) {
      errors.push(`unsafe：${file} 放宽 unsafe_code lint，仅 ${allowed} 允许（ADR 0214）`);
    }
  }
  return errors;
}

/** Cargo 清单侧：只有叶子适配器可把 `unsafe_code` 设为 allow/warn 或脱离 workspace lints。 */
export function unsafeManifestErrors(sources) {
  const errors = [];
  const allowed = UNSAFE_ALLOWED_PREFIXES.join('、');
  for (const { path: file, text } of sources) {
    if (UNSAFE_ALLOWED_PREFIXES.some(prefix => file.startsWith(prefix))) continue;
    if (/unsafe_code\s*=\s*"(?:allow|warn)"/.test(text)) {
      errors.push(`unsafe：${file} 把 unsafe_code 设为 allow/warn，仅 ${allowed} 允许（ADR 0214）`);
    }
    if (/\[lints\]\s*\n\s*workspace\s*=\s*false/.test(text)) {
      errors.push(`unsafe：${file} 脱离 workspace lints，仅 ${allowed} 允许（ADR 0214）`);
    }
  }
  return errors;
}

/** 解释器判据：生产代码不得命名 `python`/`.py` 启动后端；测试项与显式保留记号除外。 */
export function interpreterErrors(sources) {
  const errors = [];
  for (const { path: file, text } of sources) {
    if (!INTERPRETER_FREE_PREFIXES.some(prefix => file.startsWith(prefix))) continue;
    let scan = rustMask(withoutRustTestItems(text), false);
    for (const allowed of INTERPRETER_ALLOWANCES) {
      scan = scan.split(allowed).join(' '.repeat(allowed.length));
    }
    const hit = INTERPRETER_NAME.exec(scan) ?? PYTHON_PATH_LITERAL.exec(scan);
    if (hit) {
      errors.push(
        `解释器：${file} 生产代码出现解释器记号 ${hit[0]}，后端只能经 BackendSpec 与描述符声明（R1）`,
      );
    }
  }
  return errors;
}

function trackedFilePaths(root) {
  return execFileSync('git', ['ls-files', '-z'], { cwd: root, encoding: 'utf8' })
    .split('\0')
    .filter(Boolean);
}

function readIfExists(root, rel) {
  const full = path.join(root, rel);
  return fs.existsSync(full) ? fs.readFileSync(full, 'utf8') : null;
}

function walkFiles(dir, extension) {
  if (!fs.existsSync(dir)) return [];
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkFiles(full, extension));
    else if (entry.name.endsWith(extension)) out.push(full);
  }
  return out.sort();
}

/** 读取真实仓库并返回 `{errors, summary, counts}`。 */
export function checkRepository(root) {
  const errors = [];
  const bin = readIfExists(root, 'apps/workbench-desktop/src/bin/workbench.rs');
  const build = readIfExists(root, 'apps/workbench-desktop/build.rs') ?? '';
  const registered = bin === null ? [] : parseRegisteredCommands(bin);

  let catalog = null;
  try {
    catalog = loadCatalog(root);
  } catch (error) {
    errors.push(`命令目录：无法读取 ${CATALOG_PATH}（${error.message}）`);
  }

  const permissionDir = path.join(root, 'apps/workbench-desktop/permissions');
  const permissionFiles = [];
  if (fs.existsSync(permissionDir)) {
    for (const entry of fs.readdirSync(permissionDir, { withFileTypes: true })) {
      if (entry.isFile() && entry.name === 'workbench.toml') permissionFiles.push(path.join(permissionDir, entry.name));
    }
    const autoDir = path.join(permissionDir, 'autogenerated');
    if (fs.existsSync(autoDir)) {
      for (const entry of fs.readdirSync(autoDir, { withFileTypes: true })) {
        if (entry.isFile() && entry.name.endsWith('.toml')) permissionFiles.push(path.join(autoDir, entry.name));
      }
    }
  }
  const granted = parseGrantedCommands(
    permissionFiles.map(file => ({ path: path.relative(root, file), text: fs.readFileSync(file, 'utf8') })),
  );

  const uiDir = path.join(root, 'apps/workbench-desktop/ui');
  const uiFiles = [
    ...walkFiles(path.join(uiDir, 'night'), '.tsx'),
    ...walkFiles(path.join(uiDir, 'night'), '.ts'),
    ...(fs.existsSync(path.join(uiDir, 'workbench.tsx')) ? [path.join(uiDir, 'workbench.tsx')] : []),
  ];
  const appRoot = path.join(root, 'apps/workbench-desktop');
  const uiSources = uiFiles.map(file => ({ path: path.relative(appRoot, file).replaceAll('\\', '/'), text: fs.readFileSync(file, 'utf8') }));
  const uiByCommand = collectUiCommandsByFile(uiSources, catalog ? catalogCommands(catalog) : []);
  const ui = Object.keys(uiByCommand).sort();

  const manifest = catalog ? catalogCommands(catalog) : [];
  if (catalog) {
    errors.push(...commandCatalogErrors({ catalog, registered, granted, ui }));
    errors.push(...uiDeclarationErrors({ catalog, uiByCommand }));
    errors.push(...permissionsDrift(root, catalog));
    const apiSource = readIfExists(root, 'apps/workbench-desktop/ui/night/api.ts');
    if (apiSource !== null) errors.push(...apiCommandErrors(apiSource, catalog));
  }
  errors.push(...buildManifestWiringErrors(build));
  errors.push(...namingErrors(registered));

  for (const crate of [...DOMAIN_CRATES, COMPOSER_CRATE]) {
    const crateDir = path.join(root, crate);
    if (!fs.existsSync(crateDir)) {
      if (crate === 'crates/nai-workbench-host') errors.push(`边界：缺少域 crate ${crate}`);
      continue;
    }
    const cargoToml = readIfExists(root, `${crate}/Cargo.toml`) ?? '';
    const sources = walkFiles(path.join(crateDir, 'src'), '.rs').map(file => ({
      path: path.relative(root, file),
      text: fs.readFileSync(file, 'utf8'),
    }));
    errors.push(...boundaryErrors({ crate, cargoToml, sources }));
  }

  const exists = rel => fs.existsSync(path.join(root, rel));
  const uiRootEntries = fs.existsSync(uiDir) ? fs.readdirSync(uiDir) : [];
  errors.push(...retiredSurfaceErrors({ exists, uiRootEntries }));

  const scriptSources = walkFiles(path.join(root, 'scripts'), '.mjs')
    .filter(file => !file.replaceAll('\\', '/').includes('/scripts/lib/'))
    .map(file => ({
      path: path.relative(root, file).replaceAll('\\', '/'),
      text: fs.readFileSync(file, 'utf8'),
    }));
  errors.push(...harnessCallErrors(scriptSources));

  let legacyCount = 0;
  try {
    const trackedPaths = trackedFilePaths(root);
    legacyCount = trackedPaths.filter(file => /v561/i.test(file)).length;
    const contents = [];
    for (const raw of trackedPaths) {
      const file = String(raw).replaceAll('\\', '/');
      if (HISTORICAL_V561_PREFIXES.some(prefix => file.startsWith(prefix))) continue;
      if (V561_CONTENT_EXCEPTIONS.includes(file)) continue;
      if (!CODE_EXTENSIONS.some(ext => file.endsWith(ext))) continue;
      const text = readIfExists(root, file);
      if (text !== null) contents.push({ path: file, text });
    }
    errors.push(...codeSurfaceErrors({ trackedPaths, exists, contents }));
    const rustSources = trackedPaths
      .map(file => String(file).replaceAll('\\', '/'))
      .filter(file => file.endsWith('.rs'))
      .map(file => ({ path: file, text: readIfExists(root, file) ?? '' }))
      .filter(source => source.text !== '');
    errors.push(...unsafeErrors(rustSources));
    errors.push(...interpreterErrors(rustSources));
    errors.push(...desktopAdapterErrors({ sources: rustSources }));
    const manifestSources = trackedPaths
      .map(file => String(file).replaceAll('\\', '/'))
      .filter(file => file.endsWith('Cargo.toml'))
      .map(file => ({ path: file, text: readIfExists(root, file) ?? '' }))
      .filter(source => source.text !== '');
    errors.push(...unsafeManifestErrors(manifestSources));
  } catch (error) {
    errors.push(`代码面：无法读取 git 跟踪文件清单（${error.message}）`);
  }

  return {
    errors,
    counts: {
      registered: registered.length,
      manifest: manifest.length,
      granted: granted.length,
      ui: ui.length,
      legacyV561Paths: legacyCount,
    },
    summary:
      `命令目录 ${manifest.length} 条（注册 ${registered.length} / manifest ${manifest.length} / 授权 ${granted.length} / 前端字面量 ${ui.length}）；` +
      `域 crate 与 composer 边界、桌面适配器直连红线（例外 ${DESKTOP_ADAPTER_EXCEPTIONS.length} 个，只减不增）、旧壳退役与代码面零 v561/V5.6.1 自称检查完成（历史面保留 ${legacyCount} 个历史路径）；` +
      `unsafe 仅限 ${UNSAFE_ALLOWED_PREFIXES.join('、')}，引擎/桌面/领域库生产代码不得命名解释器`,
  };
}

function main() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const { errors, summary } = checkRepository(root);
  if (errors.length) {
    for (const error of errors) console.error(`工作台架构守卫失败：${error}`);
    process.exit(1);
  }
  console.log(`工作台架构守卫通过：${summary}`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
