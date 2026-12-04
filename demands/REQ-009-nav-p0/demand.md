# 需求：导航 P0 修复（权限码契约 / 多角色并集 / 死配置）

- **需求编号**: REQ-009
- **优先级**: P1
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: 菜单结构评审 P0

## 背景

1. `nav-routes.js` 使用 `org:member:read`，后端是 `org:member_read`，org_admin 的“成员”入口永久隐藏。
2. `Nav.svelte` 用 `getUserRole()` 取“最高角色”，`filterNavRoutesByRole()` 只接受单个角色；tenant_admin + org_admin 多角色用户丢失 org_admin 专属组。
3. `UserNav.svelte` 组织入口渲染 `{item.label}`，配置只有 `labelKey` → 标签为空。
4. `userNavRoutes` 无人引用，`UserNav` 自己硬编码列表，配置漂移。

## 目标（P0，不改分组与 URL）

1. 修正权限码；新增可执行契约检查：nav 的每个 `need` 必须存在于后端权限种子。
2. 导航过滤改为多角色并集：super_admin 全量；否则任一角色匹配 `allowedRoles` 即可见；单角色行为不变。
3. 用户端导航消费单一配置 `userNavItems`；修复组织入口标签；删除死代码 `userNavRoutes`。
4. 增加无依赖 Node 脚本与 `npm run check:nav`。

## 非目标

- 不重组信息架构（P1）、不改 URL/路由前缀（P2）、不改后端权限种子。

## 风险

- super_admin 将可见全部组（与后端权限一致，属预期修复）。
- 前端无测试框架，契约检查由 Node 脚本承担门禁。

## 验收

见 `acceptance.md`。
