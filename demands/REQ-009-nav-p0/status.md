# REQ-009 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-009 |
| **标题** | 导航 P0 修复（权限码契约 / 多角色并集 / 组织角色识别） |
| **状态** | 已完成 |
| **创建日期** | 2026-12-04 |
| **优先级** | P1 |
| **分配给** | DevReq009 / DevReq009b / QaReq009 / QaReq009b |
| **Worktree** | feature-REQ-009（已回收） |
| **分支** | feature/REQ-009（已合并并推送） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由菜单结构评审 P0 拆单 |
| 2026-12-04 | 开发中 | 733f2a2：权限码修正、多角色并集、userNavItems、check:nav |
| 2026-12-04 | 待验证 | QA PASS，但发现图标回归与 org 角色名域不一致 |
| 2026-12-04 | 开发中 | 1838ae4：isOrgAdminRole（owner/admin/org_admin）、图标修正、AC-007 断言 |
| 2026-12-04 | 已完成 | 合并 develop 25b6336 并推送；QA AC-001～007 全 PASS；live Vite 已热更新 |

## 交付

- `org:member:read` → `org:member_read`；新增 `npm run check:nav`（读取 42 个迁移的权限种子，负向测试可捕获假码/旧码）。
- `filterNavRoutesByRole` 支持多角色并集；`Nav` 汇总 super/tenant/org 角色；super 可见全部组。
- 用户端导航单一配置 `userNavItems`；修复组织入口空标签；删除死代码 `userNavRoutes`；submissions 图标修正。
- 新增 `lib/roles.js`：`owner|admin|org_admin` 识别为组织管理员；`permission.js` 的 `isOrgAdmin/getDefaultRoute/getFirstOrgId`、`OrgMembers`、`OrganizationDetail` 全部改用。

## 验证

- `npm run check:nav`：15 need 全部存在（42 迁移 / 92 权限码）；AC-002 5/5；AC-007 8/8。
- `npm run build`：121 modules，2.7s，0 error。
- 负向测试：注入 fake 码、恢复旧 `org:member:read`、删除种子行均非 0 退出。
- 本地 Vite（5174）已热更新，`/src/config/nav-routes.js` 与 `/src/lib/roles.js` 均为新内容。

## 遗留

- 契约脚本只校验“码存在于 permissions 表”，不校验“已授予某角色”；legacy 码仍可能误通过（当前无交集）。
- P1（IA 重组）与 P2（`/admin/*` 路由收口、面包屑、搜索）未做，见菜单评审建议。
- 空目录 `feature-REQ-009/` 被 Windows 进程占用暂无法删除（内容为空）。
