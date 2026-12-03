# 验收标准：阻断 JWT admin 快路径与 tenant_admin 自提权链

### AC-001: JWT 不再作为管理员凭据
- **前置条件**: 源码
- **测试步骤**: 1. `grep -rn 'r == "admin"' src/api` 2. 检查登录签发的 roles 3. 检查 `AgentContext::require_admin` 是否还有调用方
- **预期结果**: 无任何授权分支读取 JWT `roles` 中的 `admin`；登录不再签发 `admin`；旧 token 的 `admin` 无效果
- **类型**: 安全

### AC-002: 系统角色仅 super_admin 可分配
- **前置条件**: 调用者为 tenant_admin（非 super_admin）
- **测试步骤**: 调 `POST/DELETE /api/v1/admin/system-roles`（及 identities 下的 system-roles 接口）
- **预期结果**: 403；super_admin 调用行为不变
- **类型**: 安全

### AC-003: 租户角色按目标租户授权
- **前置条件**: 调用者为租户 A 的 tenant_admin
- **测试步骤**: 1. 给租户 A 的成员授 tenant_admin 2. 给租户 B 的成员授 tenant_admin
- **预期结果**: 1 成功；2 返回 403；租户角色接口无法授予 `super_admin` 等系统角色
- **类型**: 安全

### AC-004: 身份管理写操作仅 super_admin
- **前置条件**: 调用者为 tenant_admin
- **测试步骤**: `PUT/DELETE /api/v1/admin/identities/:id`，body 含 `password` / `is_system_admin`
- **预期结果**: 403；super_admin 可用；`/api/v1/users/me*` 自助路径不受影响
- **类型**: 安全

### AC-005: 组织写操作按租户 scope
- **前置条件**: 调用者为租户 A 的 tenant_admin
- **测试步骤**: 1. 用 `tenant_id=A` 创建组织 2. 用 `tenant_id=B` 创建 3. 删除租户 B 的组织 4. 以普通用户列组织
- **预期结果**: 1 成功；2、3 返回 403；4 只返回自己租户/所属组织，不泄露全量
- **类型**: 安全

### AC-006: 全局端点仅 super_admin
- **前置条件**: 调用者为 tenant_admin
- **测试步骤**: 访问 admin stats/status、admin api-keys、git、roles、role_permissions、permission-check
- **预期结果**: 全部 403；super_admin 行为不变
- **类型**: 安全

### AC-007: marketplace 检查不信任 JWT
- **前置条件**: JWT 含 `admin` 但 DB 无对应角色
- **测试步骤**: 调 marketplace 管理端点
- **预期结果**: 403（DB 判定）；合法 marketplace_admin/reviewer 行为不变
- **类型**: 回归

### AC-008: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`
- **预期结果**: 全部通过；无新增 clippy error
- **类型**: 回归
