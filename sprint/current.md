# 当前迭代计划

- **迭代编号**: Sprint 1
- **时间范围**: 2026-12-04
- **模式**: 用户授权并行 + 子 Agent 开发/QA/E2E

## 需求列表

| 需求编号 | 名称 | 优先级 | 状态 | 合并 |
|---------|------|--------|------|------|
| REQ-005 | 忘记密码 Token 泄漏与账号枚举 | P0 | 已完成 | 6742da0 |
| REQ-006 | JWT admin 快路径与自提权链 | P0 | 已完成 | 0b62f01 |
| REQ-007 | tenant_admin Skill 权限按租户收口 | P0 | 已完成 | ae55997 |
| REQ-009 | 导航 P0（权限码/多角色/组织角色） | P1 | 已完成 | 25b6336 |
| REQ-008 | 残余无授权/跨租户端点收口 | P0 | 已完成 | 9fbdf8c |
| REQ-010 | Skill 文件/取消更新/MCP 更新授权对齐 | P0 | 已完成 | 2757d5c |
| REQ-011 | CI 骨架与绿色基线 | P1 | 已完成 | 0cae95f + c38f8dd |
| REQ-012 | 残余硬化 P0（上传 panic + 审批一致性） | P0 | 已完成 | 344db73 |

## 当前状态

- develop：`e3677cf`，已推送 origin（`c51e6c1..e3677cf`）。
- CI：`bash scripts/ci.sh --full` 本机全绿（130 lib tests / 6 integration / admin build / fmt）。
- E2E：第一轮 23/23；第二轮 46/46 ×2；P1：回归 46/46 + 新增 26/26（REQ-013/014/015）。
- 基线：3 个历史单测失败已修复；`cargo test --lib` 130/0。
- REQ-012 P0 QA 实测：上传 201、重复 400、approve/rollback/并发/失败重试全 PASS；CI full 绿。
- 第二轮 worktree 已回收（~10.9G）；本地 8080/5174 环境已用新二进制恢复。

## 已知缺陷（REQ-012）

- 上传 panic 与审批半提交已修复（REQ-012 P0，含回退版本审批/并发）。
- 仍待处理：publish 两处顺序问题、annotated tag 降级、audit 失败不回滚。
- evaluations 读取越权；`GET /orgs/:slug` 仅登录。
- License 解析失败 fail-open；admin dist 无部署托管。
- MCP 更新与 REST 审计/绕过面仍不完全对称。

## 运维注意

- Windows 下本地 `server.exe` 运行时无法覆盖二进制，跑 `scripts/ci.sh --full` 前先停服务。
- GitHub Actions 未启用，工作流文件已就绪。

## 当前环境

- 8080/5174 服务已停（按用户要求）；PostgreSQL 容器与 55432 隧道保留。
- 重新启用：构建 `code/target/debug/server.exe` + `o2ctl services restart aion-hive-server`；前端 `o2ctl services restart aion-hive-admin`（或使用 `admin/dist` 由后端托管）。

## 状态机

- marketplace_status 全部写操作已收口到 11 个条件 UPDATE/事务；非法/并发迁移返回 409。
- 真实 PG E2E：主链 30/30、补充 19/19 PASS。
