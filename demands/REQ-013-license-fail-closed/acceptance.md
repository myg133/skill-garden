# 验收标准：License fail-closed 与配额执行

### AC-001: 配置无效 fail-closed
- **前置条件**: `AION_HIVE_LICENSE_FILE=/tmp/missing.json` 或内容非法
- **测试步骤**: 1. 创建租户/组织/Skill/用户
- **预期结果**: 返回 503 且错误信息说明 License 配置无效；服务日志有 error；不静默放行
- **类型**: 安全/配置

### AC-002: 配额生效
- **前置条件**: 合法 license（max_tenants=1、max_organizations=2、max_skills=3、max_users=2）
- **测试步骤**: 依次超出各配额
- **预期结果**: 超出时 400（配额）且消息含具体上限；未超正常；未配置 license 时不限制
- **类型**: 功能

### AC-003: 单测
- **前置条件**: 无
- **测试步骤**: `cargo test --lib license`
- **预期结果**: 覆盖有效/缺失/非法 JSON、每个配额边界、未配置
- **类型**: 回归

### AC-004: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`
- **预期结果**: 通过
- **类型**: 回归
