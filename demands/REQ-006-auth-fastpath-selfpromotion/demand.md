# 需求：阻断 JWT admin 快路径与 tenant_admin 自提权链

- **需求编号**: REQ-006
- **优先级**: P0
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: 设计评审高危 #2（`handlers/users.rs:76-88`、`helpers.rs:134-190`、`system_roles.rs`、`tenant_roles.rs`、`identities.rs`、`orgs.rs`）

## 背景

1. 登录时 tenant_admin / marketplace_admin 被写入 JWT `roles=["user","admin"]`；`require_admin` / `require_marketplace_admin*` / `AgentContext::require_admin` 看到 `admin` 直接放行，不查库、不校验 scope。
2. 注册用户自动成为 tenant_admin，因此下一次登录即可走 fast path 调管理端点。
3. 角色分配与身份管理端点仅用 `require_admin`：
   - `/admin/system-roles/*` 可把 `super_admin` 授给任意 identity（含自己）。
   - `/admin/tenant-roles/*` 可给任意 tenant 授 `tenant_admin`。
   - `PUT /admin/identities/:id` 可改任意 identity 的密码与 `is_system_admin`。
   - `POST /organizations` 接受任意 `tenant_id`；`DELETE /organizations/:id` 无归属校验；`GET /organizations` 不鉴权、不按租户过滤。
4. 全局端点（admin stats/status、admin API keys、git、roles/role_permissions、permission-check）对任意 tenant_admin 开放。

## 目标

1. **删除 JWT `admin` 快路径**：授权决策只依赖 DB（`PermissionService`），JWT 不再签发/信任 `admin` 角色；历史 token 不再享有特权。
2. **封死自提权链**：
   - 系统角色分配/撤销：仅 super_admin。
   - 租户角色分配/撤销：super_admin 或**目标租户**的 tenant_admin；不得通过租户角色获得系统角色。
   - 身份管理写操作（密码、is_system_admin、删除）：仅 super_admin；自助 `/users/me*` 保持。
   - 组织创建/删除：super_admin 或目标租户的 tenant_admin；组织列表：需登录，非 super_admin 只看自己租户/所属组织。
3. **全局端点收口**：admin stats/status、admin API keys、git、roles、role_permissions、permission-check 改为 super_admin。
4. marketplace 管理检查去掉 JWT 快路径，保留 DB 角色判定。

## 非目标

- groups / org-tools / evaluations 的跨租户 scope 收口（留待后续 REQ；本次保留 `require_admin` 现状，在 status 中记录残余风险）。
- 前端改造（现有导航已只对 super_admin 展示系统类菜单）。
- 引入新的权限框架或迁移表结构。

## 风险

- tenant_admin 的部分管理体验可能变化（系统类菜单本就不展示）。
- 无 DB 环境，角色矩阵只能静态验证 + 单测；需要 QA 做代码级复审。
- 历史 JWT 中仍有 `admin` 角色，但代码不再读取，等价于立即失效。

## 验收

见 `acceptance.md`。
