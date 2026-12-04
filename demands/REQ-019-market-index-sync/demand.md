# 需求：市场状态变更同步搜索索引

- **REQ**: REQ-019
- **优先级**: P0
- **状态**: 已就绪
- **来源**: 闭环推演 P0-4（市场发现不一致）

## 背景

Tantivy 索引只在 registry create/update 与 `approve_update` 更新；submit/approve/reject/delist/relist/admin publish/unpublish 改变 `marketplace_status`/`visibility` 后不刷新，导致 MCP `skills.search` 上架看不到、下架仍可见，直到重启重建。

## 目标

1. 新增统一 `reindex_skill(state, skill_id)`（或 service）：读取最新 Skill，调用 `search.update_skill`。
2. 在市场状态迁移成功后调用：
   - submit、approve、reject、request_delist、approve_delist、reject_delist、delist、relist；
   - approve_update、reject_update、cancel_update；
   - admin_publish、admin_unpublish；
   - 内部 publish（status/visibility 变化）。
3. 索引失败不阻断业务（warn），但不得静默；E2E 验证同一进程内搜索即时反映。
4. 不改变搜索过滤语义（status=published + scope）。

## 验收

- 上架后 MCP `skills.search` 立即可见；下架/重列后立即消失/出现（无需重启）。
- admin publish/unpublish 同样同步。
- 回归：既有 E2E 46 条、`cargo test`、CI full。
