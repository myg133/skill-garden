# 需求：评价创建修复 + publish 顺序修正

- **需求编号**: REQ-016
- **优先级**: P0
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: P1 端到端验证；REQ-012 P0 QA 遗留（publish）

## 背景

1. `POST /api/v1/evaluations` 400：`StatsRow.total: i32` 接 PG `COUNT(*)`（INT8）；且 `add_evaluation` 先插入评价、后查统计，失败会遗留已插入行。
2. `evaluations.agent_id` FK 到 `agents(agent_id)`，用户登录 subject 是 identity UUID → 用户评价先触发外键失败。
3. `publish_skill_handler`：先改 visibility 再改 status；status 失败时 visibility 已变；audit 失败在已发布后返回 500。
4. `admin_publish_skill_handler`：先置 published，再用 `let _` 忽略 tag/tarball/版本写入错误；版本写入用非幂等 `create`，失败会留“published 无版本行”。

## 目标

1. 统计列改 i64（total/success/unique），`SkillStats` 安全转换；新增迁移 043 删除 `evaluations.agent_id` 外键（保留列与索引），并更新 `db/migrations.rs` 的 include_str 列表。
2. `add_evaluation` 统计失败时删除已插入评价（补偿），或事务化。
3. `publish_skill_handler`：tarball 兜底 → 单条/事务状态更新（status+visibility+旧版本 is_current）→ audit 尽力（失败 warn，不返回 500）。
4. `admin_publish_skill_handler`：先确保 tag/tarball/version（`upsert_approved_version`），失败即返回且状态不变；再用单条/事务更新 status/marketplace_status/visibility/pre_marketplace_visibility/admin_unpublished；audit 尽力。
5. 不改变既有权限与返回结构（成功语义保持）。

## 验收

见 `acceptance.md`。
