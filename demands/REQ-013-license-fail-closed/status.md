# REQ-013 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-013 |
| **标题** | License fail-closed 与配额执行 |
| **状态** | 已完成（已合并并 E2E） |
| **创建日期** | 2026-12-04 |
| **优先级** | P1 |
| **Worktree** | feature-REQ-013 |
| **分支** | feature/REQ-013 |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | REQ-012 P1 切片 |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | REQ-012 P1 切片 |
| 2026-12-04 | 开发中 | 8c2088b：fail-closed、四类配额 |
| 2026-12-04 | 待验证 | QA 发现 direct upload/MCP create/admin identity 旁路 + 错误回显 |
| 2026-12-04 | 开发中 | a25257e + 8912a29：补齐旁路、错误脱敏、count_users、password_hash 隐藏 |
| 2026-12-04 | 已验证 | QA 实测：invalid→503、紧配额 400/201、未配置不限制、无残留旁路 |
| 2026-12-04 | 已合并 | develop b207de4 |

## 残余

- TOCTOU：count→create 无事务/约束，并发可超额。
- `skill_repo.count()` 含所有 current 非 rejected 版本行，耗尽后已有 Skill 发新版本也会被拒；后续按 is_new_skill 区分。
- MCP 配额拒绝为 JSON-RPC error，HTTP 仍 200（协议约定）。

## E2E

- E2E：非法 License 三条写路径 503；紧配额 upload/identity/register 400。
日志：`.aw/tmp/p1-verify/logs/`；回归 46/46 PASS。
