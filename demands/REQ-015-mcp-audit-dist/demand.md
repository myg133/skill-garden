# 需求：MCP 审计/授权对称性与 admin 静态托管

- **需求编号**: REQ-015（REQ-012 P1 切片）
- **优先级**: P1
- **状态**: 已就绪
- **创建日期**: 2026-12-04

## 背景

1. MCP `skills.update` 走草稿审核时未写 `marketplace_update_submitted` 审计（REST 有）。
2. MCP 与 REST 授权仍不对称：REST 允许 marketplace admin 绕过 Update 检查；MCP 的 API Key org scope 在 `api_key_org` 为空（JWT/个人场景）时直接拒绝组织 Skill 更新，即使调用者有权限。
3. admin 构建产物无托管方：Rust 不提供静态服务，nginx/helm 只代理后端。

## 目标

1. McpServer 注入 `AuditService`；MCP 草稿提交写审计事件（agent、skill id/name、action=`marketplace_update_submitted`）。
2. 授权对齐：
   - identity 具备 `super_admin`/`marketplace_admin` 系统角色时，MCP 允许 Update（与 REST 一致）。
   - 仅当认证来源为 API Key 且绑定了 org 时，执行“组织 Key 只能更新本组织 Skill”的硬门槛；`api_key_org` 为空时交由 `check_skill_permission` 决定。
3. admin 静态托管：`AION_HIVE_ADMIN_DIST`（默认 `admin/dist`）存在时，Rust 服务托管 SPA（`/`、静态资源、history fallback），API/MCP/SSE 路由优先；不改变无 dist 时的行为。
4. `.env.example`、`docs/CI.md` 或部署文档说明新变量。

## 非目标

- 不替换 nginx/helm 部署方式；仅提供内置托管选项。
- 不改前端构建产物结构。

## 验收

见 `acceptance.md`。
