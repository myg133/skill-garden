# REQ-007 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-007 |
| **标题** | tenant_admin 的 Skill 权限按租户收口 |
| **状态** | 已验证（已合并，E2E 待跑） |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq007 / QaReq007 |
| **Worktree** | feature-REQ-007 |
| **分支** | feature/REQ-007（已合并） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 需求与验收标准创建（来源：设计评审高危 #3） |
| 2026-12-04 | 开发中 | Dev 提交 af1beb4：skill_tenant_id + is_tenant_admin_of + 纯函数单测 |
| 2026-12-04 | 已验证 | QA 全项 PASS；6 个谓词单测通过；基线 3 失败不变 |
| 2026-12-04 | 已合并 | develop ae55997（合并时剔除 feature-meta/manifest.json） |

## 备注

- 组织 Skill 每次权限检查多一次 `get_org` 查询（已接受）。
- 个人 Skill / `org.tenant_id=NULL` 不再被任意 tenant_admin 放行。
- 残余：groups/org_tools 等端点仍用消费级 `require_admin`（REQ-006 非目标，后续 REQ）。
- E2E：待运行 R7-001/R7-002。
