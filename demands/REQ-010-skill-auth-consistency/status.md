# REQ-010 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-010 |
| **标题** | Skill 读写授权一致性（文件读取 / 取消更新 / MCP 更新） |
| **状态** | 已验证（已合并，E2E 待跑） |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq010 / QaReq010 |
| **Worktree** | feature-REQ-010 |
| **分支** | feature/REQ-010（已合并） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由设计评审高危 #4/#6/#7 拆单 |
| 2026-12-04 | 开发中 | af7af0a：文件读取 Read、cancel-update Update、MCP 更新审核流 |
| 2026-12-04 | 已验证 | QA 全项 PASS；MCP 构造/权限/草稿流核对通过 |
| 2026-12-04 | 已合并 | develop 2757d5c |

## 行为变更（需知会）

- MCP `skills.update` 对 `listed`/`pending_update` 不再直接改主字段，改为写 `draft_content` 并置 `pending_update`（与 REST 一致）；MCP 客户端可能感知返回语义变化。
- MCP 无 identity / API Key 组织不匹配一律拒绝。
- 组织 Skill 的纯 Member（&lt; Developer）作者不能取消自己的待审更新（沿用 Update 权限模型）。

## 遗留

- MCP 草稿路径未写 `marketplace_update_submitted` 审计（REST 有）。
- MCP 与 REST 在 marketplace admin 绕过、JWT 无 org 的 API Key 上仍不完全对称。
- 无新增自动化测试；由 E2E 覆盖主路径。
