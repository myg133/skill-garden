# REQ-008 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-008 |
| **标题** | 残余无授权/跨租户端点收口 |
| **状态** | 已完成 |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq008 / DevReq008b / QaReq008 / QaReq008b / E2ERun2 |
| **Worktree** | feature-REQ-008（已回收） |
| **分支** | feature/REQ-008（已合并并推送） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由 REQ-006 QA 残余清单整理 |
| 2026-12-04 | 开发中 | 1328fd7：首轮收口 |
| 2026-12-04 | 待验证 | QA 发现 org-slug 组端点 + 前端 403 回归 |
| 2026-12-04 | 开发中 | cd89dac：org_groups 11 handler + 归属校验；前端按组织加载 |
| 2026-12-04 | 已验证 | QA 复审 PASS |
| 2026-12-04 | 已合并 | develop 9fbdf8c |
| 2026-12-04 | 已完成 | E2E R8-001～013 全 PASS（两次 46/46）；已推送 6681454 |

## E2E 证据

- org-tools 全局/跨租户：403；reject 他人工具：403。
- 跨租户组织详情/组列表/组写：403。
- tools/execute 跨组织：403；sandboxes 列表：403。
- sessions 只返回本人；declare 他人会话 401。
- 日志：`.aw/tmp/e2e/e2e-verify3.log`。

## 残余（转 REQ-012）

- `GET /evaluations`、`GET /evaluations/:id` 仍仅登录；delete 仍 `require_admin` 或创建者。
- `GET /orgs/:slug` 仅登录。
- 组织列表非 super 分页语义不精确（无越权）。
