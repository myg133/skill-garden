# 当前迭代计划

- **迭代编号**: Sprint 1
- **时间范围**: 2026-12-04（夜间并行）
- **模式**: 用户授权并行开发（覆盖单人 WIP=1）；每个 REQ 独立 worktree，BA 负责合并与最终验证

## 需求列表

| 需求编号 | 名称 | 优先级 | 状态 | 开发 | Worktree |
|---------|------|--------|------|------|----------|
| REQ-005 | 忘记密码 Token 泄漏与账号枚举 | P0 | 开发中 | DevReq005 | feature-REQ-005 |
| REQ-006 | JWT admin 快路径与自提权链 | P0 | 开发中 | DevReq006 | feature-REQ-006 |
| REQ-007 | tenant_admin Skill 权限按租户收口 | P0 | 开发中 | DevReq007 | feature-REQ-007 |

## 计划

1. **并行开发**：三个 Dev 子 Agent 各自在 worktree 实现，互不越界（005 仅 forgot，006 排除 check_skill_perm，007 排除 require_admin）。
2. **QA**：每个 REQ 完成后独立 QA（复跑 check/单测/integration + 代码级权限矩阵核对）。
3. **E2E**：podman 起 PostgreSQL，HTTP 模式起服务，Deno/HTTP 脚本覆盖：
   - forgot-password 无 token、无枚举、限流；
   - tenant_admin 自授 super_admin / 改他人密码 / 跨租户授角色 → 403；
   - 跨租户 Skill 修改 → 403；
   - 组织列表按租户过滤。
4. **合并顺序**：REQ-005 → REQ-007 → REQ-006（减少 helpers.rs 冲突），每次合并后 `cargo check`。
5. **收尾**：全量测试 + E2E 复跑 → 回收 worktree → 更新 BA 状态 → push develop（已获用户授权）→ 晨会报告。

## 进度

- 总需求: 3 | 已完成: 0 | 进行中: 3 | 待开始: 0

## 残余风险（本次不处理）

- groups / org-tools 端点仍用 `require_admin`（DB is_any_admin，跨租户未收口）→ 候选 REQ-008。
- 前端 admin dist 无部署托管。
- License 文件解析失败 fail-open（无告警）。
