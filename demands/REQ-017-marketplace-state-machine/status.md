# REQ-017 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-017 |
| **标题** | 市场状态机原子化 |
| **状态** | 已完成 |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq017 / DevReq017b / VerifyReq017 / VerifyReq017b |
| **Worktree** | feature-REQ-017（已回收） |
| **分支** | feature/REQ-017 |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 生命周期梳理后拆单 |

## 状态历史（续）

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 开发中 | f6ba1f5：11 个条件迁移方法 + 矩阵单测 + handler 收口 |
| 2026-12-04 | 待验证 | QA 发现 approve_update 丢弃 draft.content |
| 2026-12-04 | 开发中 | 12059ca：应用 content、pre_visibility SQL COALESCE、relist 清 reason |
| 2026-12-04 | 已完成 | 真实 PG/HTTP 主链 30/30 + 补充 19/19 PASS；合并 e3677cf 并推送 |

## 迁移矩阵

| 动作 | 起始 | 结果 |
|---|---|---|
| submit | NULL/rejected/delisted/unlisted | pending_review + pre 快照 |
| approve | pending_review | listed + visibility=marketplace |
| reject | pending_review | rejected + 恢复 pre |
| request_delist | listed | pending_delist + reason |
| approve_delist | pending_delist | delisted + 恢复 pre |
| reject_delist | pending_delist | listed |
| delist | listed | delisted + 恢复 pre |
| relist | delisted/unlisted | listed + marketplace + 清 reason |
| begin_update | listed/pending_update | pending_update + draft |
| approve_update | pending_update（事务） | 应用 description/content/tags + listed + 清 draft |
| discard_update | pending_update | listed + 清 draft |

## 残余（后续）

- `admin_unpublished` 列保留，历史 true 不清零（无写入）。
- `unlisted` 为遗留状态，仅 relist 接受。
- 无状态历史表；delist reason 仍在 `review_comment`。
- 直接 `POST /skills`（无 git repo）后 approve 会 500（既有）。
