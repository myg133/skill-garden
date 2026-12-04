# 验收标准：残余无授权/跨租户端点收口

### AC-001: org-tools 授权
- **前置条件**: 租户 A/B 各有组织与工具
- **测试步骤**: 1. A 的 tenant_admin 调 `GET /org-tools`、`GET /org-tools/:tool` 2. 调用 `POST /org-tools/:b_tool/reject`、`DELETE /org-tools/:b_tool`
- **预期结果**: 全局列表仅 super_admin；按组织/工具查询需组织成员；reject/delete 需组织 Admin；跨租户 403
- **类型**: 安全

### AC-002: tools/execute 边界
- **前置条件**: A、B 两个组织
- **测试步骤**: 1. A 成员以 `org_id=B` 调 `/tools/execute` 2. 请求体带 `docker_image` 覆盖 3. 调 `/tools/execute-platform`
- **预期结果**: 1 → 403；2 → 忽略请求体镜像，仅使用 DB 已批准实现；3 → 仅 super_admin
- **类型**: 安全

### AC-003: sandboxes 授权
- **前置条件**: 普通登录用户 / tenant_admin
- **测试步骤**: 1. `GET /sandboxes`、`POST /sandboxes/release`（org 非本人） 2. `/admin/sandboxes*`
- **预期结果**: 用户态列表仅 super_admin 或按 scope；release 需目标组织成员；admin 路由仅 super_admin
- **类型**: 安全

### AC-004: 组织详情与分组
- **前置条件**: 租户 A/B
- **测试步骤**: 1. B 用户读 A 的组织 `GET /organizations/:id` 2. B 的 tenant_admin 列 A 组织分组、建/改/删组、列组成员
- **预期结果**: 均 403；A 的组织成员/该租户 tenant_admin 正常
- **类型**: 安全

### AC-005: 会话全局管理员
- **前置条件**: tenant_admin 用户
- **测试步骤**: 1. `GET /sessions` 2. `POST /sessions/:other/end`
- **预期结果**: 仅返回自己的会话；结束他人会话 401/403；super_admin 行为不变
- **类型**: 安全

### AC-006: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`
- **预期结果**: 通过（3 个基线失败由 REQ-011 修复）；无新增失败
- **类型**: 回归
