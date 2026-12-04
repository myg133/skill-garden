# 需求：治理补齐（评价/审计/下架原因/安装计数/状态历史）

- **REQ**: REQ-023
- **优先级**: P2
- **状态**: 已就绪
- **来源**: 闭环推演 P2-8/9

## 目标

1. **评价/审计补齐 tenant/org**
   - `evaluations` 增加 `tenant_id`、`organization_id`（migration），创建时从 Skill 归属推导并写入。
   - 审计写入（REST/MCP/兼容层）尽可能填 tenant_id/organization_id，而不是恒为 NULL。
2. **下架原因独立列**
   - 新增 `marketplace_delist_reason`；request_delist 写入；relist 清空；review_comment 不再承载下架原因。
3. **安装计数覆盖所有路径**
   - REST 下载 token/安装、CLI（若走 REST）、MCP install 均递增；避免重复计数（同一 token 只计一次或明确定义）。
4. **状态历史**
   - 新增 `skill_state_transitions(id, skill_id, from_status, to_status, market_from, market_to, action, actor, reason, created_at)`。
   - 市场与内部状态迁移成功后写一条；提供 `GET /admin/skills/:id/transitions`（super/marketplace admin）。
5. **市场运营报表**
   - 扩展现有 marketplace stats：按状态计数、近 7 天 transition 数、安装总数；保持响应向后兼容。

## 验收

- 迁移可重复执行；评价/审计行含 tenant/org（可推导时）。
- 下架原因独立存取，relist 清空。
- MCP 与 REST 安装都计数（且不重复）。
- 状态历史可查、报表返回新增字段；E2E + CI full。
