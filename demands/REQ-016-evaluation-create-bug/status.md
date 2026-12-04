# REQ-016 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-016 |
| **标题** | 评价创建接口修复（类型/FK） |
| **状态** | 已完成 |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | DevReq016 |
| **Worktree** | feature-REQ-016（已回收） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | P1 端到端验证发现 |
| 2026-12-04 | 开发中 | 扩展范围：评价 StatsRow/FK/补偿 + publish/admin publish 顺序 |

## 状态历史（续）

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 待验证 | QA 发现 AVG numeric / UNEST / pre_visibility CHECK 仍阻断 |
| 2026-12-04 | 开发中 | e1ef09f：SQL 修复、迁移 044、tarball fail-closed |
| 2026-12-04 | 已完成 | 真实 PG/HTTP 全项 PASS；合并 c51e6c1 并推送；worktree 回收 |

## 真实验证

- 迁移 043/044 记录、外键删除、CHECK 允许 group/tenant，重启幂等。
- 用户评价 3 条 201；total/success/unique/avg/confidence 正确；无 FK/NUMERIC/UNNEST 错误。
- publish scope=organization：published/org_visible/current，旧版本下线，tarball 补齐。
- admin publish：tag/version 先写、状态后写；无仓库失败状态不变；重复 400 不移动 tag；group/tenant pre_visibility 不再撞 CHECK。
- CI full 绿（133 lib / 6 integration / admin build）。

## 残余

- upload 不带 owner_id 时作者无 Skill 读/发布权限（既有行为）。
- 并发同名发布的锁序死锁风险；confidence 公式在 3..10 区间超出 [0,1]（既有）。
- 评价补偿删除非事务（AC 允许）。
