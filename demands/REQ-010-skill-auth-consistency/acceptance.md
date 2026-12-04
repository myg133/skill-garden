# 验收标准：Skill 读写授权一致性

### AC-001: 文件读取需 Read 权限
- **前置条件**: 私有 Skill（owner=个人 A）、组织 Skill（org X）、市场 Skill
- **测试步骤**: 1. 无关用户 B 读 A 的私有 Skill 文件列表与文件内容 2. A 本人读取 3. 组织成员读取组织 Skill 4. 市场 Skill 由登录用户读取
- **预期结果**: 1 → 403；2/3 正常；4 按 Read 规则允许；无 identity 的 Token → 403
- **类型**: 安全

### AC-002: cancel-update 授权
- **前置条件**: 组织 Skill 处于 `pending_update`，作者为 A，组织管理员为 B，无关用户 C
- **测试步骤**: 1. C 调 cancel-update 2. B 调 3. A 调
- **预期结果**: C → 403 且 draft 不变；A/B 成功清空 draft 并恢复 `listed`
- **类型**: 安全

### AC-003: MCP 更新走审核
- **前置条件**: 已上架 Skill（identity A 所有），API Key 绑定 A 或组织
- **测试步骤**: 1. MCP `skills.update` 修改 content 2. 查询该 Skill 3. 无 identity/跨组织 Key 调用
- **预期结果**: 1 返回提交审核语义，`marketplace_status=pending_update`、`draft_content` 有值、主字段未变；3 → Access denied
- **类型**: 安全

### AC-004: 非市场 Skill 直接更新
- **前置条件**: 私有/草稿 Skill，owner A
- **测试步骤**: MCP `skills.update` 修改 content
- **预期结果**: 直接更新成功，与 REST 行为一致
- **类型**: 回归

### AC-005: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`
- **预期结果**: 通过（基线 3 失败由 REQ-011 处理）；无新增失败
- **类型**: 回归
