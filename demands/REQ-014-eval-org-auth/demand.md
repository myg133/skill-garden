# 需求：评价/组织读取授权与组织列表分页

- **需求编号**: REQ-014（REQ-012 P1 切片）
- **优先级**: P1
- **状态**: 已就绪
- **创建日期**: 2026-12-04

## 背景

1. `GET /evaluations?skill_id=`、`GET /evaluations/:id` 仅登录即可读取任意 Skill 的评价；`DELETE` 仍用 `require_admin`（DB is_any_admin）或创建者。
2. `GET /orgs/:slug` 仅登录，可读任意组织元数据。
3. `GET /organizations` 非 super 分支按“每租户 limit/offset”拼接，分页语义错误、无总数。

## 目标

1. 评价读取按 Skill `Read` 权限校验；`get_evaluation` 通过其 `skill_id` 反查 Skill。
2. 评价删除：仅创建者（identity/agent 匹配）或 super_admin；不再用 `require_admin`。
3. `GET /orgs/:slug`：按组织成员/该租户 tenant_admin/super 校验。
4. 组织列表：
   - super：`tenant_id` 过滤 + 正确 `limit/offset`，返回 `total`。
   - 非 super：聚合其 tenant_admin 租户组织 + 所属组织，去重排序后统一 `offset/limit` 切片，返回 `total`。
5. 不改前端（`/orgs/:slug` 前端未引用；组织列表调用不变）。

## 验收

见 `acceptance.md`。
