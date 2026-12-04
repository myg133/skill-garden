# 验收标准：治理补齐

### AC-001: 评价 tenant/org
- **前置条件**: 组织 Skill / 个人 Skill
- **测试步骤**: 创建评价后查 `evaluations` 行
- **预期结果**: 组织 Skill 的评价含 organization_id 与 tenant_id；个人 Skill 为空/可空；可推导时不为 NULL
- **类型**: 数据

### AC-002: 审计 tenant/org
- **前置条件**: 组织/租户上下文操作
- **测试步骤**: 查询 audit_log_entries
- **预期结果**: 能推导时 tenant_id/organization_id 非 NULL；无法推导时保持 NULL 且有说明
- **类型**: 数据

### AC-003: 下架原因独立
- **前置条件**: listed Skill
- **测试步骤**: request_delist(reason) → 查列；relist → 再查
- **预期结果**: reason 写入独立列；review_comment 不再承载；relist 清空原因
- **类型**: 功能

### AC-004: 安装计数
- **前置条件**: MCP install 与 REST 下载/安装
- **测试步骤**: 两种路径安装后查 `install_count`
- **预期结果**: 均递增；同一安装不重复计数；失败不计数
- **类型**: 功能

### AC-005: 状态历史与报表
- **前置条件**: 完成若干生命周期迁移
- **测试步骤**: `GET /admin/skills/:id/transitions`；市场统计接口
- **预期结果**: 每次成功迁移一条历史（from/to/action/actor/time）；报表含状态计数与近 7 天迁移数；权限 super/marketplace admin
- **类型**: 功能

### AC-006: 回归
- **前置条件**: 无
- **测试步骤**: 迁移在全新库可执行；cargo fmt/check/test/integration；CI full；E2E 主链
- **预期结果**: 通过
- **类型**: 回归
