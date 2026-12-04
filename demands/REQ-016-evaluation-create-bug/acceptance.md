# 验收标准：评价创建修复 + publish 顺序修正

### AC-001: 用户评价创建
- **前置条件**: 用户 A 登录，私有/已发布 Skill
- **测试步骤**: 1. `POST /api/v1/evaluations` 2. `GET /evaluations?skill_id=...` 3. `GET /skills/:id/stats`
- **预期结果**: 201；评价落库；统计 total/success/unique 正确；无 INT4/INT8 错误；无 FK 错误
- **类型**: 功能

### AC-002: 评价失败不半提交
- **前置条件**: 可注入统计失败（代码审查/单测）
- **测试步骤**: 统计查询失败场景
- **预期结果**: 已插入评价被删除/事务回滚，返回错误且列表无脏数据
- **类型**: 一致性

### AC-003: publish 顺序
- **前置条件**: `approved` Skill，tarball 不存在
- **测试步骤**: `POST /skills/:id/publish`（scope=organization）
- **预期结果**: tarball 先补齐；status=published 且 visibility=org_visible 一次成功；旧版本 is_current=false；audit 失败只 warn；无 500 后已改状态
- **类型**: 一致性

### AC-004: admin publish 顺序
- **前置条件**: 未 listed 的 Skill；Git 仓库存在/不存在两种
- **测试步骤**: `POST /admin/skills/:id/publish`
- **预期结果**: 仓库存在：tag/version 先写入（upsert），再置 published/listed/visibility；仓库不存在：返回错误且 status/marketplace_status/visibility 均不变；重复调用不破坏既有 tag/version
- **类型**: 一致性

### AC-005: 迁移与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`；`scripts/ci.sh --full`；E2E：用户评价 + publish/admin publish
- **预期结果**: 通过；迁移 043 在重启后可执行
- **类型**: 回归
