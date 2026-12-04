# 需求：评价创建接口修复（类型/FK）

- **需求编号**: REQ-016
- **优先级**: P0（功能不可用）
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: REQ-012 P1 端到端验证

## 背景

`POST /api/v1/evaluations` 实测 400：

```
error occurred while decoding column "total": Rust type i32 (as SQL type INT4)
is not compatible with SQL type INT8
```

`src/db/repositories/evaluation.rs` 的 `StatsRow.total: i32`，PG `COUNT(*)` 返回 `INT8`。`add_evaluation` 先插入评价、后查统计，失败时已落库（非原子）。

另：用户登录 subject 为 identity UUID，而 `evaluations.agent_id` 仍 FK 到 `agents(agent_id)`；用户身份直接评价会先触发外键失败。

## 目标

1. 修正统计列类型（i64）并补测试。
2. 评价主体模型对齐身份：`agent_id` 改为可空/改存 identity，或迁移到 `skill_evaluations`；外键与用户评价路径一致。
3. 评价写入与统计更新在同一事务/失败回滚。
4. 补 E2E：用户创建评价成功并出现在列表/统计中。

## 验收

待排期补 acceptance.md。
