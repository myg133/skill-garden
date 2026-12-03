# 验收标准：清理 develop 双树并回收游离 License 功能

### AC-001: 嵌套副本已移除
- **前置条件**: `feature/REQ-004` 分支已提交
- **测试步骤**: 1. 在 worktree 执行 `git ls-files code | wc -l` 2. 执行 `ls src/Cargo.toml`
- **预期结果**: 计数为 0；根树 `src/`、`Cargo.toml`、`admin/`、`docs/` 仍存在
- **类型**: 功能

### AC-002: License 服务可编译并有单测
- **前置条件**: 依赖已就绪
- **测试步骤**: 1. `cargo check --all-targets` 2. `cargo test --lib license`
- **预期结果**: 均通过；license 模块单测全绿
- **类型**: 功能

### AC-003: 租户配额校验生效
- **前置条件**: `AION_HIVE_LICENSE_FILE` 指向 `{"max_tenants":1}`，库中已有 1 个租户
- **测试步骤**: 1. 以 super_admin 调 `POST /api/v1/tenants` 2. 不配置 license 再调一次
- **预期结果**: 配置 license 时返回 400 且消息包含 `Tenant quota exceeded`；未配置时行为与改动前一致
- **类型**: 功能

### AC-004: 现有租户流程不回归
- **前置条件**: 无
- **测试步骤**: 1. 审查 `create_tenant_handler` diff 2. `cargo test --test integration`
- **预期结果**: 企业模式 `admin_email` 必填与 tenant_admin 分配逻辑保留；集成测试通过
- **类型**: 回归

### AC-005: 单独产物已备份
- **前置条件**: 无
- **测试步骤**: `ls .aw/exports/REQ-004/zread-wiki`
- **预期结果**: wiki 目录存在（BA 已完成）
- **类型**: 流程
