#!/usr/bin/env node
/**
 * 导航契约检查（无第三方依赖）
 *
 * 1. nav 配置中的每个 need 都必须存在于后端权限种子
 *    （src/db/migrations/*.sql 中 INSERT INTO permissions 的 VALUES 首列）。
 * 2. 校验 filterNavRoutesByRole 的多角色并集行为（AC-002）。
 */
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import {
  adminNavRoutes,
  userNavItems,
  filterNavRoutesByRole,
} from '../src/config/nav-routes.js';
import { isOrgAdminRole } from '../src/lib/roles.js';

const here = dirname(fileURLToPath(import.meta.url));
const migrationsDir = resolve(here, '../../src/db/migrations');
const prefix = '[check:nav]';
let failed = false;

function fail(message) {
  failed = true;
  console.error(`${prefix} FAIL ${message}`);
}

function info(message) {
  console.log(`${prefix} ${message}`);
}

// ---------- 收集 nav 声明的权限码 ----------
const needs = [];
for (const group of adminNavRoutes) {
  for (const tab of group.tabs || []) {
    if (tab.need) needs.push({ code: tab.need, source: `${group.key} ${tab.href}` });
  }
}
for (const item of userNavItems) {
  if (item.need) needs.push({ code: item.need, source: `user ${item.href}` });
}

// ---------- 解析权限种子 ----------
const seedFiles = readdirSync(migrationsDir).filter(name => name.endsWith('.sql')).sort();
const seedCodes = new Set();
let seedFileCount = 0;

for (const file of seedFiles) {
  const sql = readFileSync(join(migrationsDir, file), 'utf8');
  const insertRe = /INSERT\s+INTO\s+permissions\b[\s\S]*?VALUES([\s\S]*?);/gi;
  let insert;
  while ((insert = insertRe.exec(sql))) {
    seedFileCount += 1;
    const rowRe = /\(\s*'([^']+)'/g;
    let row;
    while ((row = rowRe.exec(insert[1]))) seedCodes.add(row[1]);
  }
}

if (seedFileCount === 0) {
  fail(`未在 ${migrationsDir} 解析到任何 INSERT INTO permissions 种子`);
}

// ---------- 校验每个 need 都存在 ----------
for (const need of needs) {
  if (!seedCodes.has(need.code)) {
    fail(`权限码 "${need.code}" 不存在于权限种子（来源: ${need.source}）`);
  }
}

// ---------- AC-002: 多角色并集 ----------
// 成员管理已并入组织详情页（OrganizationDetail.svelte + OrgOverviewHeader 的 members 页签），
// 导航不再有独立的 members 组：组织/成员入口是 org 组，租户管理是 tenants 组。
// 这里校验的是同一件事——组织管理员能进组织侧、进不了租户侧，多角色取并集。
const keysOf = groups => groups.map(group => group.key);
const hasGroup = (roles, key) => keysOf(filterNavRoutesByRole(roles)).includes(key);

const cases = [
  ['org_admin 可见组织组', () => assert.equal(hasGroup(['org_admin'], 'org'), true)],
  ['org_admin 不含租户组', () => assert.equal(hasGroup(['org_admin'], 'tenants'), false)],
  ['tenant_admin 可见租户组', () => assert.equal(hasGroup(['tenant_admin'], 'tenants'), true)],
  ['tenant_admin + org_admin 并集含组织与租户', () => {
    const keys = keysOf(filterNavRoutesByRole(['tenant_admin', 'org_admin']));
    assert.equal(keys.includes('org'), true);
    assert.equal(keys.includes('tenants'), true);
  }],
  ['super_admin 返回全部组', () => assert.deepEqual(keysOf(filterNavRoutesByRole(['super_admin'])), keysOf(adminNavRoutes))],
  ['未知角色返回空', () => assert.deepEqual(filterNavRoutesByRole(['no_such_role']), [])],
];

for (const [name, run] of cases) {
  try {
    run();
  } catch (error) {
    fail(`AC-002 断言失败: ${name} — ${error.message}`);
  }
}

if (failed) {
  process.exit(1);
}

// ---------- AC-007: 组织管理员角色识别 ----------
const orgRoleCases = [
  ['owner', true],
  ['admin', true],
  ['org_admin', true],
  ['reviewer', false],
  ['developer', false],
  ['member', false],
  ['', false],
  [undefined, false],
];

for (const [role, expected] of orgRoleCases) {
  try {
    assert.equal(isOrgAdminRole(role), expected);
  } catch (error) {
    fail(`AC-007 断言失败: isOrgAdminRole(${JSON.stringify(role)}) 应为 ${expected} — ${error.message}`);
  }
}

if (failed) {
  process.exit(1);
}

info(`通过：${needs.length} 个 need 均存在于权限种子（${seedFiles.length} 个迁移文件，${seedCodes.size} 个权限码）`);
info(`通过：AC-002 多角色并集 ${cases.length}/${cases.length}`);
info(`通过：AC-007 组织管理员角色识别 ${orgRoleCases.length}/${orgRoleCases.length}`);
