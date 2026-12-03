# REQ-006 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-006 |
| **标题** | 阻断 JWT admin 快路径与 tenant_admin 自提权链 |
| **状态** | 已完成 |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq006 / DevReq006b / QaReq006 / QaReq006b |
| **Worktree** | feature-REQ-006（已回收） |
| **分支** | feature/REQ-006（已合并并推送） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 需求与验收标准创建（来源：设计评审高危 #2） |
| 2026-12-04 | 开发中 | 52ae7d5：删 JWT 快路径、system/tenant 角色/identity/org 收口、全局端点 super |
| 2026-12-04 | 待验证 | QA 初审 PASS（AC-001~008），但发现 admin/users 等残余裸路由 |
| 2026-12-04 | 开发中 | 4a555f6：admin/users、webhooks、gitlab-sync、permissions/check、identities create、org members、skill_upload 收口 |
| 2026-12-04 | 已验证 | QA 复审 delta 全部 PASS；无新增阻断 |
| 2026-12-04 | 已合并 | develop 0b62f01 |
| 2026-12-04 | 已完成 | E2E 23/23 PASS（含 R6-001~015）；worktree 已回收；develop 已推送 |

## E2E 证据（两次复跑全绿）

| 用例 | 结果 |
|---|---|
| 自授 super_admin、改他人密码/is_system_admin、跨租户授 tenant_admin、跨租户建组织 | 全部 403 |
| 组织列表隔离 | 仅返回本租户组织 |
| admin/users list/disable/delete、webhooks list/add/delete、permissions/check、gitlab-sync | 全部 403 |
| 跨租户组织成员 add/remove | 全部 403 |

日志：`.aw/tmp/e2e/e2e-verify.log`、`e2e-verify-2.log`。

## 残余越权面（既有，本次未处理 → REQ-008）

1. `POST /org-tools/:id/reject` 完全无授权；`GET /org-tools`、`GET /org-tools/:id` 无授权。
2. `POST /tools/execute` 无组织成员校验，`docker_image` 可被请求体覆盖；`execute-platform` 无门控。
3. `GET /sandboxes`、`POST /sandboxes/release` 仅需登录；`/admin/sandboxes*` 用 `require_admin`。
4. `GET /organizations/:id` 无组织校验。
5. `groups.rs`、`sessions.rs`、`evaluations.rs` 仍用 `require_admin`（跨租户）。
6. 组织列表非 super 分页语义不精确（无越权）。
