#!/usr/bin/env node
// 工作台架构守卫：命令面单一真源、版本前缀冻结、域 crate 边界、旧壳退役（规划阶段 0）。
//
// 为什么是一个 Node 脚本：命令注册面（Rust 的 `generate_handler!` 与 `build.rs` manifest）、
// 权限授予面（Tauri 权限 TOML）与前端调用面（TS 字符串）分属三种语言。只有把它们放进同一份
// 判据，「UI 调用 ⊆ 已注册 = 已授权」才可能有一条可复核的答案；此前三处各有手工清单，
// 已经漂移出 23 条不存在的旧命令和 5 条没有命令的授权。
//
// 判据分四组：
// 1. command surface：`invoke_handler`、`build.rs` manifest、权限授予、前端命令字面量；
// 2. naming：已审计的 `v561_*` 命令可作为遗留基线收缩，但禁止新增任何版本前缀命令；
// 3. boundary：域 crate（`nai-workbench-host`，以及阶段 4 的 `nai-studio`）不得出现
//    Tauri / rusqlite / 桌面依赖；
// 4. retired：阶段 1 删除的旧壳、旧界面、旧权限与旧测试不得回归。
//
// 所有解析函数都是纯函数（输入源码文本），可被 `tests/v561/workbench-architecture.test.cjs`
// 以合成夹具单独验证；`checkRepository` 只负责读取真实仓库并汇总错误。

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CATALOG_PATH, catalogCommands, loadCatalog, permissionsDrift, validateCatalog } from './workbench-commands.mjs';
export { validateCatalog };

/** 已审计的 38 条版本前缀命令。只允许收缩（阶段 3 重命名），不允许新增。 */
export const LEGACY_V561_COMMANDS = [
  'v561_live_status', 'v561_trial_enter', 'v561_trial_control', 'v561_trial_semantic',
  'v561_semantic_settings', 'v561_tts_settings', 'v561_tts_voices', 'v561_voice_library',
  'v561_voice_record', 'v561_trial_status', 'v561_live_prepare', 'v561_live_begin_local',
  'v561_live_begin_audio', 'v561_live_begin_library', 'v561_narrative_library',
  'v561_story_skill', 'v561_memory', 'v561_playback_checkpoint_command',
  'v561_unattended_safety', 'v561_session_evidence', 'v561_local_scene', 'v561_live_start',
  'v561_live_prepare_content', 'v561_live_play_prepared', 'v561_live_ask', 'v561_faq_preview',
  'v561_faq_drill', 'v561_faq_replay', 'v561_chat_config', 'v561_confirmed_faq_catalog',
  'v561_live_inbox', 'v561_live_safety', 'v561_live_stop', 'v561_live_config',
  'v561_live_default_config', 'v561_live_setup_checks', 'v561_video_catalog',
  'v561_live_import_knowledge',
];

/** 域 crate 的 Cargo.toml 中禁止出现的依赖名（版本前缀或具体实现层）。 */
export const FORBIDDEN_DOMAIN_DEPS = ['tauri', 'rusqlite', 'nai-foundation-sqlite', 'nai-workbench-desktop'];

/** 域 crate 源码中禁止出现的实现层引用（剥注释后匹配）。 */
export const FORBIDDEN_DOMAIN_CODE = [/\btauri::/, /\brusqlite\b/, /\bnai_foundation_sqlite\b/];

/** 域 crate 路径（阶段 4 之前只有 host 存在；缺失时跳过但记入 summary）。 */
export const DOMAIN_CRATES = ['crates/nai-workbench-host', 'crates/nai-studio'];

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
];

/** 旧界面根目录下仅允许保留的条目；其余旧模块视为已删除。 */
export const ALLOWED_UI_ROOT = ['night', 'v561-voice.tsx', 'v561-voice.css'];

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
export function collectUiCommandsByFile(sources) {
  const out = new Map();
  for (const { path: file, text } of sources) {
    const code = stripComments(text);
    const found = new Set();
    for (const m of code.matchAll(/['"`](v561_[a-z0-9_]+)['"`]/g)) found.add(m[1]);
    for (const m of code.matchAll(/\binvoke\s*(?:<[^>]*>)?\s*\(\s*['"`]([a-z][a-z0-9_]*)['"`]/g)) found.add(m[1]);
    for (const m of code.matchAll(/\bcommand\s*:\s*['"`]([a-z][a-z0-9_]*)['"`]/g)) found.add(m[1]);
    for (const name of found) {
      if (!out.has(name)) out.set(name, []);
      out.get(name).push(file);
    }
  }
  return Object.fromEntries([...out.entries()].map(([name, files]) => [name, [...new Set(files)].sort()]));
}

/**
 * 收集前端可能调用的命令名。
 * - 任意 `'v561_<name>'` 字面量（技能卡片等数据驱动命令）；
 * - `invoke(...)` 的第一个字符串参数（重命名后不带前缀的调用）；
 * - `command: '<name>'` 字段（数据表声明）。
 */
export function collectUiCommands(sources) {
  return Object.keys(collectUiCommandsByFile(sources)).sort();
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

/** 命令目录声明的 UI 入口必须与实际调用文件逐一相符（`v561_live_config` 这类间接命令应为空）。 */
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

/** 版本前缀冻结：遗留基线可收缩，但新增命令不得带 `v561_` 前缀。 */

export function namingErrors(registered) {
  const baseline = new Set(LEGACY_V561_COMMANDS);
  const errors = [];
  for (const name of registered) {
    if (name.startsWith('v561_') && !baseline.has(name)) {
      errors.push(`命名：新增命令 ${name} 不得使用版本前缀 v561_（使用稳定域名词）`);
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

/** 域 crate 边界：禁止 Tauri / SQLite / 桌面依赖与实现层引用。 */
export function boundaryErrors({ crate, cargoToml, sources }) {
  const errors = [];
  const deps = parseCargoDependencyNames(cargoToml).filter(name => FORBIDDEN_DOMAIN_DEPS.includes(name));
  for (const dep of deps) errors.push(`边界：域 crate ${crate} 不得依赖 ${dep}`);
  for (const { path: file, text } of sources) {
    const code = stripComments(text);
    for (const pattern of FORBIDDEN_DOMAIN_CODE) {
      if (pattern.test(code)) errors.push(`边界：${file} 出现禁止的实现层引用 ${pattern}`);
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
  const bin = readIfExists(root, 'apps/workbench-desktop/src/bin/v561_voice_workbench.rs');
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
      if (entry.isFile() && entry.name === 'v561-voice.toml') permissionFiles.push(path.join(permissionDir, entry.name));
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
    ...(fs.existsSync(path.join(uiDir, 'v561-voice.tsx')) ? [path.join(uiDir, 'v561-voice.tsx')] : []),
  ];
  const appRoot = path.join(root, 'apps/workbench-desktop');
  const uiSources = uiFiles.map(file => ({ path: path.relative(appRoot, file).replaceAll('\\', '/'), text: fs.readFileSync(file, 'utf8') }));
  const uiByCommand = collectUiCommandsByFile(uiSources);
  const ui = Object.keys(uiByCommand).sort();

  const manifest = catalog ? catalogCommands(catalog) : [];
  if (catalog) {
    errors.push(...commandCatalogErrors({ catalog, registered, granted, ui }));
    errors.push(...uiDeclarationErrors({ catalog, uiByCommand }));
    errors.push(...permissionsDrift(root, catalog));
  }
  errors.push(...buildManifestWiringErrors(build));
  errors.push(...namingErrors(registered));

  for (const crate of DOMAIN_CRATES) {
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

  const uiRootEntries = fs.existsSync(uiDir) ? fs.readdirSync(uiDir) : [];
  errors.push(...retiredSurfaceErrors({
    exists: rel => fs.existsSync(path.join(root, rel)),
    uiRootEntries,
  }));

  return {
    errors,
    counts: { registered: registered.length, manifest: manifest.length, granted: granted.length, ui: ui.length },
    summary:
      `命令目录 ${manifest.length} 条（注册 ${registered.length} / manifest ${manifest.length} / 授权 ${granted.length} / 前端字面量 ${ui.length}）；` +
      `域 crate 边界与旧壳退役检查完成`,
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
