# 验收标准：MCP 审计/授权对称性与 admin 静态托管

### AC-001: MCP 草稿审计
- **前置条件**: 已上架 Skill；MCP API Key 更新触发 `draft_content`
- **测试步骤**: 调用 MCP `skills.update` 后查询审计日志
- **预期结果**: 存在 `marketplace_update_submitted` 事件，含 identity/agent 与 skill 标识；无 identity 时不写
- **类型**: 功能

### AC-002: marketplace admin 对齐
- **前置条件**: identity 具备 `marketplace_admin`（非 Skill owner）
- **测试步骤**: MCP `skills.update`
- **预期结果**: 与 REST 一致，允许进入更新/草稿流程；super_admin 同样允许
- **类型**: 权限

### AC-003: API Key org scope 不误杀
- **前置条件**: 无 org 的 JWT/个人 Key，调用者是组织成员/tenant_admin
- **测试步骤**: MCP 更新该组织 Skill
- **预期结果**: 由 `check_skill_permission` 判定；有权限则成功，无权限拒绝；绑 org 的 API Key 仍只能更新本组织 Skill
- **类型**: 权限

### AC-004: admin 静态托管
- **前置条件**: 执行 `npm run build` 生成 `admin/dist`；设置/默认 `AION_HIVE_ADMIN_DIST`
- **测试步骤**: 启动服务后请求 `/`、`/assets/*`、`/login`（history fallback）、`/api/v1/skills`、`/health`
- **预期结果**: 前端页面/资源正常；SPA 深链回 index；API/MCP/SSE 行为不变；无 dist 时行为不变
- **类型**: 功能

### AC-005: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`；`scripts/ci.sh --full`（服务停止时）
- **预期结果**: 通过
- **类型**: 回归
