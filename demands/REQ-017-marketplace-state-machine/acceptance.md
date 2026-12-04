# 验收标准：市场状态机原子化

### AC-001: 单一迁移入口
- **前置条件**: 源码
- **测试步骤**: 检查 marketplace 各 handler 是否只调用 repository 迁移方法；是否仍有对 `marketplace_status/visibility` 的多步直接 UPDATE
- **预期结果**: 每个动作一个条件 UPDATE/事务；`WHERE` 包含期望状态；0 行返回 409
- **类型**: 一致性

### AC-002: 提交/审核链
- **前置条件**: `status=published` 的 Skill
- **测试步骤**: submit → approve；另一条 submit → reject
- **预期结果**: NULL→pending_review（保存 pre）；pending_review→listed（visibility marketplace）；pending_review→rejected（恢复 pre）；重复/非法顺序 409 且状态不变
- **类型**: 功能/并发

### AC-003: 下架/重新上架
- **前置条件**: listed Skill
- **测试步骤**: 1. request_delist → approve_delist 2. 直接 delist 3. relist
- **预期结果**: listed→pending_delist→delisted（恢复 pre）；listed→delisted；delisted→listed（visibility marketplace）；三套下架实现合并；`admin_unpublished` 不再变化
- **类型**: 功能

### AC-004: 更新草稿
- **前置条件**: listed Skill
- **测试步骤**: 1. 编辑（REST/MCP）→ pending_update + draft 2. approve_update 3. 另一条 reject_update/cancel_update
- **预期结果**: draft 与 pending_update 原子写入；approve 应用 description/tags 并置 listed、清 draft；reject/cancel 清 draft、置 listed；中途失败不半提交
- **类型**: 一致性

### AC-005: 并发
- **前置条件**: 同一 Skill 两个并发 approve/delist
- **测试步骤**: 并发请求
- **预期结果**: 仅一个成功；另一个 409；无非法状态/可见性组合
- **类型**: 并发

### AC-006: 回归
- **前置条件**: 无
- **测试步骤**: `cargo fmt --check`、`cargo check --all-targets`、`cargo test --lib`、`cargo test --test integration`、真实 PG E2E 主链
- **预期结果**: 通过
- **类型**: 回归
