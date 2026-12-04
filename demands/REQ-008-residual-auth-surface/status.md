# REQ-008 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-008 |
| **标题** | 残余无授权/跨租户端点收口 |
| **状态** | 已验证（已合并，E2E 待跑） |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq008 / DevReq008b / QaReq008 / QaReq008b |
| **Worktree** | feature-REQ-008 |
| **分支** | feature/REQ-008（已合并） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由 REQ-006 QA 残余清单整理 |
| 2026-12-04 | 开发中 | 1328fd7：org-tools/tools/sandboxes/org/groups/sessions 首轮收口 |
| 2026-12-04 | 待验证 | QA 发现 org-slug 组端点仍裸奔 + 前端两页 403 回归 |
| 2026-12-04 | 开发中 | cd89dac：org_groups 11 个 handler scope + 归属校验；session declare；OrgTools/Groups 前端改按组织 |
| 2026-12-04 | 已验证 | QA 复审全部 PASS；两个页面 tenant/org admin 不再 403 |
| 2026-12-04 | 已合并 | develop 9fbdf8c |

## 残余（记录，另立 REQ）

- `GET /evaluations`、`GET /evaluations/:id` 仍仅登录（跨 Skill/租户读取）；delete 仍 `require_admin` 或创建者。
- `GET /orgs/:slug` 仅登录，可读任意组织元数据（`GET /organizations/:id` 已收口）。
- 组织列表非 super 分页语义不精确（无越权）。
