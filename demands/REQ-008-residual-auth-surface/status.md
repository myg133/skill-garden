# REQ-008 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-008 |
| **标题** | 残余无授权/跨租户端点收口（评审高危 #2 余波 + #5） |
| **状态** | 开发中 |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq008 |
| **Worktree** | feature-REQ-008 |
| **分支** | feature/REQ-008 |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由 REQ-006 QA 残余清单整理 |
| 2026-12-04 | 开发中 | 范围：org-tools、tools/execute、sandboxes、组织详情、groups、group_members、sessions |

## 范围

- org-tools：list/list_all/reject/delete 按组织成员/Admin/super 收口。
- tools/execute：组织成员校验；忽略 `docker_image` 覆盖；platform execute super-only。
- sandboxes：用户态与 `/admin/*` 按 super/org scope。
- `GET /organizations/:id`：组织成员/该租户 tenant_admin/super。
- groups + group_members：按组织成员/Admin 收口。
- sessions：全局管理员改为 super_admin，tenant_admin 仅本人。
