# REQ-012 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-012 |
| **标题** | 残余硬化（评价授权 / 上传崩溃 / 审批一致性 / License） |
| **状态** | 开发中（P0：上传 panic + 审批一致性） |
| **创建日期** | 2026-12-04 |
| **优先级** | P0/P1 |
| **分配给** | DevReq012 |
| **Worktree** | feature-REQ-012 |
| **分支** | feature/REQ-012 |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由 REQ-008/010 残余与第二轮 E2E 发现整理 |
| 2026-12-04 | 开发中 | 本轮只做 P0：`process_upload`/rollback 的 sync block_on；approve 先状态后 git 的半提交 |

## P0 范围

- `skill_git.rs::process_upload`、`rollback_version*` 改 async，消除 async runtime 内 `Handle::block_on`。
- `approve_skill_handler` 改为 git tag → version 记录 → status；失败时状态不变并尽力清理 tag/version。
- 附带评估 publish 两处是否有同型顺序问题。

## 待排期（P1）

- evaluations 读取/删除授权。
- `GET /orgs/:slug`。
- License fail-open / 配额未执行。
- MCP 审计与 REST 对称性；admin dist 托管；组织列表分页。
