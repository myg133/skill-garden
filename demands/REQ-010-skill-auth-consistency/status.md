# REQ-010 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-010 |
| **标题** | Skill 读写授权一致性（文件读取 / 取消更新 / MCP 更新） |
| **状态** | 已完成 |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq010 / QaReq010 / E2ERun2 |
| **Worktree** | feature-REQ-010（已回收） |
| **分支** | feature/REQ-010（已合并并推送） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由设计评审高危 #4/#6/#7 拆单 |
| 2026-12-04 | 开发中 | af7af0a：文件 Read、cancel Update、MCP 审核流 |
| 2026-12-04 | 已验证 | QA 全项 PASS |
| 2026-12-04 | 已合并 | develop 2757d5c |
| 2026-12-04 | 已完成 | E2E R10-001～010 全 PASS（两次 46/46）；已推送 6681454 |

## E2E 证据

- 私有 Skill 文件：无关用户 403，owner 200。
- 组织 Skill pending_update：无关用户 cancel 403，作者 200。
- MCP listed 更新：返回提交审核，DB `pending_update` + `draft_content`，主字段未变。
- 跨组织 API Key / 无 identity：Access denied。
- 日志：`.aw/tmp/e2e/e2e-verify3.log`。

## 行为变更

- MCP `skills.update` 对已上架/待审 Skill 改为草稿审核流（breaking，需知会客户端）。
- MCP 无 identity 一律拒绝。

## 遗留（转 REQ-012）

- MCP 草稿路径缺 `marketplace_update_submitted` 审计。
- MCP 与 REST 在 marketplace admin 绕过、API Key 无 org 场景仍不对称。
- 组织 Skill 纯 Member 作者不能取消自己的待审更新（沿用权限模型）。
