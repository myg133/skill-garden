# REQ-006 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-006 |
| **标题** | 阻断 JWT admin 快路径与 tenant_admin 自提权链 |
| **状态** | 已验证（已合并，E2E 待跑） |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq006 / DevReq006b / QaReq006 / QaReq006b |
| **Worktree** | feature-REQ-006 |
| **分支** | feature/REQ-006（已合并） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 需求与验收标准创建（来源：设计评审高危 #2） |
| 2026-12-04 | 开发中 | 52ae7d5：删 JWT 快路径、system/tenant 角色/identity/org 收口、全局端点 super |
| 2026-12-04 | 待验证 | QA 初审 PASS（AC-001~008），但发现 admin/users 等残余裸路由 |
| 2026-12-04 | 开发中 | 4a555f6：admin/users、webhooks、gitlab-sync、permissions/check、identities create、org members、skill_upload 收口 |
| 2026-12-04 | 已验证 | QA 复审 delta 全部 PASS；无新增阻断 |
| 2026-12-04 | 已合并 | develop 0b62f01 |

## 已关闭

- JWT `admin` 快路径全部移除；登录不再签发 admin；旧 token 失效。
- 系统角色分配/撤销、identity 管理写操作、租户角色、组织创建/删除/列表、全局 admin 端点、admin/users、webhooks、gitlab-sync、permission-check、org 成员/统计、skill_upload 组织路径。
- tenant_admin 无法再自授 super_admin、改他人密码、跨租户授角色/建删组织/加删成员。

## 残余越权面（既有，本次未处理 → REQ-008 候选）

1. **`POST /org-tools/:id/reject` 完全无授权**；`GET /org-tools`、`GET /org-tools/:id` 无授权。
2. `POST /tools/execute`、`/tools/execute-platform` 无组织成员校验，`docker_image` 可被请求体覆盖。
3. `GET /sandboxes`、`POST /sandboxes/release` 仅需登录；`/admin/sandboxes*` 用 `require_admin`。
4. `GET /organizations/:id` 无租户/组织校验（列表已 scope）。
5. `groups.rs`、`sessions.rs`、`evaluations.rs` 仍用 `require_admin`（DB is_any_admin，跨租户）。
6. 组织列表非 super 分页语义不精确（每租户独立 limit/offset），无越权。

## E2E

待运行 `.aw/tmp/e2e/security-e2e.ts`（R5/R6/R7 + admin 路由补充用例）。
