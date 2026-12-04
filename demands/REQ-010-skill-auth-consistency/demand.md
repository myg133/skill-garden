# 需求：Skill 读写授权一致性（文件读取 / 取消更新 / MCP 更新）

- **需求编号**: REQ-010
- **优先级**: P0
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: 设计评审高危 #4、#6、#7

## 背景

1. `GET /skills/:id/files` 与 `/skills/:id/files/*path` 只要求登录 Token，不调用 Skill 权限检查，可读私有/草稿源码。
2. `POST /skills/:id/cancel-update` 对组织 Skill 的授权是空 `if`，任意登录用户可清空他人待审稿并恢复 `listed`。
3. MCP `skills.update` 只比较 API Key 的 org/owner，直接 `registry.update_skill`：绕过市场审核（listed/pending_update 不写 draft_content）、不校验组织角色，与 REST 两套逻辑。

## 目标

1. 两个文件读取接口复用 `check_skill_perm(Read)`（身份缺失 → 403）。
2. `cancel-update` 复用 Skill Update 权限（作者/所有者/组织管理员/该租户 tenant_admin），删除空 `if`。
3. MCP `skills.update` 与 REST 对齐：
   - 使用 `PermissionService::check_skill_permission`（带 skill tenant）判定 Update；
   - `listed` / `pending_update` 写入 `draft_content` 并置 `pending_update`，不直接改主字段；
   - 其他状态直接更新；
   - 无 identity 或越权 → 明确错误。
4. 不改变 REST 既有行为；MCP 返回结构保持。

## 非目标

- 不重构 evaluations 列表可见性（记录为后续）。
- 不改 marketplace 状态机实现（REQ-012 候选）。

## 风险

- MCP 客户端可能依赖“直接更新已上架 Skill”的旧行为；这是要修的安全问题，需在 CHANGELOG/status 记录。
- 文件接口对 agent API Key 要求 identity_id，缺失时会被拒绝（预期）。
- 无 DB 环境，跨租户/审核流需 E2E 验证。

## 验收

见 `acceptance.md`。
