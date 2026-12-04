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
| REQ-008 | 残余无授权/跨租户端点收口 | P0 | 已验证（待 E2E） | 9fbdf8c |
| REQ-010 | Skill 文件/取消更新/MCP 更新授权对齐 | P0 | 已验证（待 E2E） | 2757d5c |
| REQ-011 | CI 骨架与绿色基线 | P1 | 已验证（CI 已绿） | 0cae95f + c38f8dd |
| REQ-012 | evaluations 读取/删除 + `GET /orgs/:slug` | P1 | 待排期 | — |

## 当前状态

- develop：`c38f8dd`（fmt 收尾），本地领先远端 5 个提交；未 push。
- CI：`bash scripts/ci.sh --full` 已在本机全绿（130 lib tests、6 integration、admin build、fmt）。
- E2E：第一轮 23/23；第二轮（REQ-008/010 用例）进行中。
- 第二轮已清理 3 个 worktree，回收 ~10.9G。
- 基线：3 个历史单测失败已由 REQ-011 修复（`cargo test --lib` 130/0）。

## 残余风险

- evaluations list/get 仅登录；delete 仍 `require_admin` 或创建者。
- `GET /orgs/:slug` 仅登录。
- MCP 更新与 REST 仍不完全对称（marketplace admin 绕过、API Key 无 org 场景）。
- 前端 admin dist 仍无部署托管；License 解析失败 fail-open。
- `feature-REQ-009/` 空目录被 Windows 进程占用（无影响）。
