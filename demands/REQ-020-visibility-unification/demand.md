# 需求：Skill 读取可见性统一

- **REQ**: REQ-020
- **优先级**: P1
- **状态**: 已就绪
- **来源**: 闭环推演 P1-5

## 背景

REST 列表、详情（`check_skill_permission`）、MCP `filter_skills_visible_mcp`、搜索后过滤是四套规则；`group_visible` 只看“属于任意组”，`tenant_visible` 用 owner_id 比 tenant_id，`shared` 未实现；`group_skills` 表未参与鉴权。

## 目标

1. 单一判定：`PermissionService::can_read_skill(identity, skill/字段)`，覆盖：
   - super_admin；发布态 marketplace；owner/author；
   - 组织成员；
   - group_visible：用户在 `group_skills` 关联的任一组；
   - tenant_visible：用户在该 Skill 所属租户（任一组织成员或该租户 tenant_admin）；
   - shared：登录用户 + 已发布（语义可文档化）。
2. REST 列表/详情、MCP `skills.list/info/search/install` 共用同一判定；搜索先按 Tantivy scope 召回，再用该判定后过滤。
3. 移除列表里的自定义 visibility 分支；N+1 查询可接受，后续优化。
4. 保持分页/总数语义（过滤后计算）。

## 验收

- 矩阵 E2E：private/org/tenant/group/marketplace/shared × owner/member/tenant_admin/group 成员/陌生人。
- MCP 与 REST 同 Skill 同用户结果一致。
- 现有 46 + 26 E2E 无回归；CI full。
