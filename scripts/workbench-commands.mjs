#!/usr/bin/env node
// 工作台命令目录（`schemas/workbench/commands.json`）的加载、校验与派生。
//
// 单一真源：命令名、所属域、所需权限、Cargo 目标与 UI 入口只写在目录里；
// `apps/workbench-desktop/build.rs` 从目录派生 manifest，`permissions/v561-voice.toml`
// 的手工权限块由本脚本 `--write` 生成（`--check` 只校验漂移），架构守卫在校验时对照目录。
//
// 用法：
//   node scripts/workbench-commands.mjs --check
//   node scripts/workbench-commands.mjs --write

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const CATALOG_PATH = 'schemas/workbench/commands.json';
export const PERMISSIONS_PATH = 'apps/workbench-desktop/permissions/v561-voice.toml';

function isNonEmptyString(value) {
  return typeof value === 'string' && value.trim().length > 0;
}

export function loadCatalog(root) {
  const full = path.join(root, CATALOG_PATH);
  return JSON.parse(fs.readFileSync(full, 'utf8'));
}

/** 结构校验；返回错误列表（空数组表示通过）。 */
export function validateCatalog(catalog) {
  const errors = [];
  if (!catalog || typeof catalog !== 'object') return ['命令目录：根必须是对象'];
  if (catalog.schema_version !== 1) errors.push(`命令目录：schema_version 必须为 1（实际 ${catalog.schema_version}）`);
  if (!isNonEmptyString(catalog.cargo_target)) errors.push('命令目录：缺少 cargo_target');
  if (!isNonEmptyString(catalog.source)) errors.push('命令目录：缺少 source');
  if (!Array.isArray(catalog.permissions) || catalog.permissions.length === 0) {
    errors.push('命令目录：permissions 必须是非空数组');
  }
  if (!Array.isArray(catalog.commands) || catalog.commands.length === 0) {
    errors.push('命令目录：commands 必须是非空数组');
    return errors;
  }
  const permissions = new Map();
  for (const group of Array.isArray(catalog.permissions) ? catalog.permissions : []) {
    if (!isNonEmptyString(group?.identifier)) {
      errors.push('命令目录：权限缺少 identifier');
      continue;
    }
    if (permissions.has(group.identifier)) errors.push(`命令目录：权限重复 ${group.identifier}`);
    if (!isNonEmptyString(group.description)) errors.push(`命令目录：权限 ${group.identifier} 缺少 description`);
    if (typeof group.manual !== 'boolean') errors.push(`命令目录：权限 ${group.identifier} 的 manual 必须是布尔值`);
    permissions.set(group.identifier, group);
  }
  const names = new Set();
  const used = new Map();
  for (const command of catalog.commands) {
    if (!isNonEmptyString(command?.name)) {
      errors.push('命令目录：命令缺少 name');
      continue;
    }
    if (names.has(command.name)) errors.push(`命令目录：命令重复 ${command.name}`);
    names.add(command.name);
    if (!isNonEmptyString(command.domain)) errors.push(`命令目录：${command.name} 缺少 domain`);
    if (!permissions.has(command.permission)) {
      errors.push(`命令目录：${command.name} 引用了未定义权限 ${command.permission}`);
    } else {
      used.set(command.permission, (used.get(command.permission) ?? 0) + 1);
    }
    if (!Array.isArray(command.ui) || command.ui.some(entry => !isNonEmptyString(entry))) {
      errors.push(`命令目录：${command.name} 的 ui 必须是字符串数组`);
    }
  }
  for (const [identifier, group] of permissions) {
    const count = used.get(identifier) ?? 0;
    if (group.manual === true && count === 0) {
      errors.push(`命令目录：手工权限 ${identifier} 没有任何命令`);
    }
    if (group.manual === false) {
      const derived = `allow-${[...names].find(name => identifier === `allow-${name.replaceAll('_', '-')}`) ?? ''}`;
      if (count !== 1 || !names.has(derived.slice('allow-'.length).replaceAll('-', '_'))) {
        errors.push(`命令目录：自动权限 ${identifier} 必须恰好对应一条同名命令`);
      }
    }
  }
  return errors;
}

/** 目录中的命令名（保持目录顺序）。 */
export function catalogCommands(catalog) {
  return (catalog.commands ?? []).map(command => command.name);
}

/** 手工权限块（按目录 permissions 顺序分组，组内按命令目录顺序）。 */
export function manualPermissionBlocks(catalog) {
  const blocks = [];
  for (const group of catalog.permissions ?? []) {
    if (group.manual !== true) continue;
    const commands = (catalog.commands ?? []).filter(command => command.permission === group.identifier).map(c => c.name);
    blocks.push({ identifier: group.identifier, description: group.description, commands });
  }
  return blocks;
}

function tomlString(value) {
  return JSON.stringify(value);
}

/** 由目录渲染 `permissions/v561-voice.toml` 的手工权限内容。 */
export function renderPermissionsToml(catalog) {
  return manualPermissionBlocks(catalog)
    .map(block => [
      '[[permission]]',
      `identifier = ${tomlString(block.identifier)}`,
      `description = ${tomlString(block.description)}`,
      `commands.allow = [${block.commands.map(tomlString).join(', ')}]`,
    ].join('\n'))
    .join('\n\n') + '\n';
}

/** 校验 on-disk 权限文件与目录是否漂移。 */
export function permissionsDrift(root, catalog) {
  const full = path.join(root, PERMISSIONS_PATH);
  const expected = renderPermissionsToml(catalog);
  const actual = fs.existsSync(full) ? fs.readFileSync(full, 'utf8').replaceAll('\r\n', '\n') : '';
  if (actual === expected) return [];
  return [`权限漂移：${PERMISSIONS_PATH} 与 ${CATALOG_PATH} 不一致，运行 node scripts/workbench-commands.mjs --write`];
}

function main() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const args = new Set(process.argv.slice(2));
  const catalog = loadCatalog(root);
  const errors = validateCatalog(catalog);
  if (errors.length) {
    for (const error of errors) console.error(error);
    process.exit(1);
  }
  if (args.has('--write')) {
    fs.writeFileSync(path.join(root, PERMISSIONS_PATH), renderPermissionsToml(catalog), 'utf8');
    console.log(`已写入 ${PERMISSIONS_PATH}（${manualPermissionBlocks(catalog).length} 组手工权限，${catalog.commands.length} 条命令）`);
    return;
  }
  if (args.has('--check') || args.size === 0) {
    const drift = permissionsDrift(root, catalog);
    if (drift.length) {
      for (const error of drift) console.error(error);
      process.exit(1);
    }
    console.log(`工作台命令目录通过：${catalog.commands.length} 条命令，${catalog.permissions.length} 组权限，${PERMISSIONS_PATH} 无漂移`);
    return;
  }
  console.error('用法：node scripts/workbench-commands.mjs [--check|--write]');
  process.exit(2);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
