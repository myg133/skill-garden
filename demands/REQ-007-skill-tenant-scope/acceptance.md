# 验收标准：tenant_admin 的 Skill 权限按租户收口

### AC-001: 权限检查带租户
- **前置条件**: 源码
- **测试步骤**: 1. 检查 `check_skill_permission` 签名 2. `grep -n "is_any_admin" src/services/permission.rs`
- **预期结果**: 新参数 `skill_tenant_id: Option<Uuid>`；Skill 权限路径不再调用 `is_any_admin`；tenant_admin 仅在租户匹配时放行
- **类型**: 安全

### AC-002: 调用方解析租户
- **前置条件**: 组织拥有的 Skill（org.tenant_id = T）
- **测试步骤**: 审查 `helpers::check_skill_perm*`
- **预期结果**: 通过 OrganizationRepository 取 `tenant_id` 传入；个人 Skill 传 `None`；`org.tenant_id = NULL` 时不触发 tenant_admin 放行
- **类型**: 功能

### AC-003: 纯函数单测
- **前置条件**: 无
- **测试步骤**: `cargo test --lib`
- **预期结果**: 覆盖租户匹配、不匹配、`None`、多租户分配、无 tenant_admin 角色
- **类型**: 功能

### AC-004: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --test integration`
- **预期结果**: 全部通过
- **类型**: 回归

### AC-005: 跨租户拒绝（证据）
- **前置条件**: 租户 A 的 tenant_admin，租户 B 的 Skill
- **测试步骤**: 代码级推演 + 单测覆盖谓词
- **预期结果**: `tenant_admin_covers(assignments_A, tenant_B) == false`，权限检查返回拒绝
- **类型**: 安全
