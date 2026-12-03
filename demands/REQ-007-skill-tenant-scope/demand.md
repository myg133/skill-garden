# 需求：tenant_admin 的 Skill 权限按租户收口

- **需求编号**: REQ-007
- **优先级**: P0
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: 设计评审高危 #3（`services/permission.rs:123-133, 268-277`）

## 背景

`check_skill_permission` 在第 2 步直接 `is_any_admin(identity)`：只要调用者是**任意租户**的 tenant_admin，就跳过 owner/org 角色判断，对任意 Skill 放行。tenant A 的管理员因此可以 Update/Delete/Approve 租户 B 的 Skill。注释写的是"对其租户下所有 skill"，实现完全没有比较 Skill 所属租户。

## 目标

1. `PermissionService::check_skill_permission` 增加 Skill 所属租户参数（`Option<Uuid>`），tenant_admin 仅在 `tenant_id` 匹配其 `tenant_role_assignments` 时放行。
2. `helpers::check_skill_perm` / `_db` / `_raw` 在组织拥有的 Skill 上解析所属组织→`tenant_id` 并传入；个人 Skill 传 `None`（tenant_admin 不再全局放行）。
3. super_admin 全量放行、owner/author/org 角色的原有逻辑保持不变。
4. 提取可单测的纯函数（如 `tenant_admin_covers(assignments, tenant_id)`），覆盖匹配/不匹配/无租户/多租户场景。
5. 其余 `is_any_admin` 使用点保持现状（供 REQ-006 的端点收口复用）。

## 非目标

- 不改 `require_admin` 的端点语义（REQ-006 处理）。
- 不改 marketplace 审核的角色判定。
- 不做权限缓存。

## 风险

- 组织归属查询增加一次 DB 读取（每次 Skill 权限检查一次）；可接受，后续可缓存。
- 个人 Skill 不再被任意 tenant_admin 管理，属于预期收紧。
- 无 DB 环境，跨租户拒绝只能静态验证 + 纯函数单测。

## 验收

见 `acceptance.md`。
