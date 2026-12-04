# 验收标准：导航 P0 修复

### AC-001: 权限码与后端一致
- **前置条件**: 无
- **测试步骤**: `cd admin && npm run check:nav`
- **预期结果**: 退出码 0；nav 中不再出现 `org:member:read`；脚本读取 `src/db/migrations/*.sql` 的权限种子逐项校验，缺失时打印具体条目并非 0 退出
- **类型**: 契约

### AC-002: 多角色并集
- **前置条件**: 纯函数测试
- **测试步骤**: 导入 `filterNavRoutesByRole` 并断言：
  1. `['org_admin']` 包含 `members` 组；
  2. `['tenant_admin']` 不包含 `members`；
  3. `['tenant_admin','org_admin']` 包含 `members`（旧实现会丢）；
  4. `['super_admin']` 返回全部组；
  5. 未知角色返回空。
- **预期结果**: 全部成立；`Nav.svelte` 传入角色数组，不再取“最高角色”
- **类型**: 功能

### AC-003: 用户端组织入口
- **前置条件**: 有 org 角色的用户
- **测试步骤**: 审查 `UserNav.svelte` 与配置
- **预期结果**: 组织入口渲染 `labelKey` 对应文案（非空）；`hasOrgAccess` 逻辑保留
- **类型**: 缺陷修复

### AC-004: 单一配置源
- **前置条件**: 无
- **测试步骤**: `grep -rn "userNavRoutes" admin/src`；检查 `UserNav` 列表来源
- **预期结果**: `userNavRoutes` 已删除；`UserNav` 从 `userNavItems` 渲染；无第二份硬编码列表
- **类型**: 可维护性

### AC-005: 构建
- **前置条件**: `npm install` 完成
- **测试步骤**: `cd admin && npm run build`
- **预期结果**: Vite 构建成功，无语法/导入错误
- **类型**: 回归

### AC-006: 路由与后端不变
- **前置条件**: 无
- **测试步骤**: `git diff` 审查
- **预期结果**: 仅改 admin 配置/导航/脚本与 package.json；无 URL、后端、i18n 文案变更
- **类型**: 回归

### AC-007: 组织管理员角色识别
- **前置条件**: 后端组织角色值为 `owner` / `admin` / `reviewer` / `developer` / `member`（`models/org_membership.rs`）
- **测试步骤**: 1. 检查 `permission.js` 的 `isOrgAdmin`、`getDefaultRoute`、`getFirstOrgId` 2. 检查 `OrgMembers.svelte`、`OrganizationDetail.svelte` 的组织管理员判定 3. `npm run check:nav` 的角色纯函数断言
- **预期结果**: 角色 `admin` 与 `owner`（兼容旧值 `org_admin`）均被识别为组织管理员；org-only admin 登录后可进入管理布局并看到菜单；`reviewer/developer/member` 不被误判
- **类型**: 缺陷修复

