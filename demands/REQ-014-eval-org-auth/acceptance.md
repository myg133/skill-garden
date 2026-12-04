# 验收标准：评价/组织读取授权与组织列表分页

### AC-001: 评价读取按 Skill 权限
- **前置条件**: 私有 Skill（owner A）与市场 Skill
- **测试步骤**: 1. B `GET /evaluations?skill_id=私有` 2. B `GET /evaluations/{market_eval}` 3. A 读取
- **预期结果**: 1/2 → 403；3 → 200；市场 Skill 评价按 Read 规则允许
- **类型**: 安全

### AC-002: 评价删除权限
- **前置条件**: 评价创建者 A、无关用户 B、super_admin S
- **测试步骤**: B/A/S 分别 DELETE
- **预期结果**: B → 403；A → 200；S → 200；tenant_admin 不再能删他人评价
- **类型**: 安全

### AC-003: 组织 slug 读取
- **前置条件**: 租户 A/B 的组织
- **测试步骤**: B 用户 `GET /orgs/{A_slug}`；A 组织成员读取
- **预期结果**: B → 403；成员/该租户 tenant_admin/super → 200
- **类型**: 安全

### AC-004: 组织列表分页
- **前置条件**: 多个租户/组织
- **测试步骤**: 1. super 带 tenant_id/limit/offset 2. 非 super limit=1,offset=1
- **预期结果**: `data/total` 一致；非 super 正确切片且不重复、不泄露未授权组织
- **类型**: 功能

### AC-005: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`
- **预期结果**: 通过
- **类型**: 回归
