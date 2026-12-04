# REQ-012 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-012 |
| **标题** | 残余硬化（P0：上传 panic + 审批一致性） |
| **状态** | P0 已完成；P1 拆分至 REQ-013/014/015 |
| **创建日期** | 2026-12-04 |
| **优先级** | P0/P1 |
| **分配给** | DevReq012 / DevReq012b / QaReq012 / QaReq012b |
| **Worktree** | feature-REQ-012 |
| **分支** | feature/REQ-012（已合并） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由 REQ-008/010 残余与第二轮 E2E 发现整理 |
| 2026-12-04 | 开发中 | 5f0282b：process_upload/rollback async 化；approve 改为 git→version→status |
| 2026-12-04 | 待验证 | QA 发现回退版本无法审批、失败清理误删既有 tag |
| 2026-12-04 | 开发中 | 8b7cfe0：版本 upsert、tag 快照/恢复、条件状态迁移 |
| 2026-12-04 | 已验证 | QA 实测：上传 201、重复 400、approve/rollback/并发/失败重试全 PASS |
| 2026-12-04 | 已合并 | develop 344db73 |

## P0 实测（QA，独立 18080 + DB）

- 上传：201，`pending_review`，`git_tag=""`，无 panic；重复版本 400。
- approve：200；tag + `skill_versions` + status 顺序正确。
- 无 repo 时 approve：500、状态仍 pending、无 version/tag；恢复后重试 200。
- rollback→pending 版本：approve 200 并补 `git_tag`；重复 approve 400 且既有 tag SHA 不变。
- 并发 approve：一 200 success、一 200 already approved；refs 未被误删。
- rollback 接口两次 200，无 `block_on` panic。

## P1 拆分（并行中）

- REQ-013：License fail-closed + max_users/organizations/skills 配额。
- REQ-014：评价读取/删除授权、`GET /orgs/:slug`、组织列表分页。
- REQ-015：MCP 草稿审计/授权对称性、admin dist 内置托管。

## 遗留（记录）

- `publish_skill_handler` / `admin_publish_skill_handler` 仍有“先状态后 git/版本”的顺序问题。
- annotated tag 在失败恢复时降级为 lightweight。
- transition Err 删除版本行的极窄并发竞态；audit 失败不回滚（既有）。
- evaluations 读取/删除、`GET /orgs/:slug`、License fail-open、admin dist 托管等仍在 backlog。
