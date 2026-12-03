# 当前迭代计划

- **迭代编号**: Sprint 1
- **时间范围**: 2026-12-04（夜间并行）
- **模式**: 用户授权并行开发 + 子 Agent 验证（E2E）

## 需求列表

| 需求编号 | 名称 | 优先级 | 状态 | 合并 |
|---------|------|--------|------|------|
| REQ-005 | 忘记密码 Token 泄漏与账号枚举 | P0 | 已完成 | develop 6742da0 |
| REQ-006 | JWT admin 快路径与自提权链 | P0 | 已完成 | develop 0b62f01 |
| REQ-007 | tenant_admin Skill 权限按租户收口 | P0 | 已完成 | develop ae55997 |
| REQ-008 | 残余无授权/跨租户端点收口 | P0 | 已就绪（待排期） | — |

## 进度

- 总需求: 3 交付 + 1 待排期 | 已完成: 3 | 进行中: 0
- develop HEAD：`0b62f01`，已推送 origin（`c5b2c93..0b62f01`）
- E2E：`security-e2e.ts` 23/23 PASS（两次复跑）；日志 `.aw/tmp/e2e/e2e-verify*.log`
- 构建门禁：`cargo check --all-targets` 通过；`cargo test --test integration` 6/6；`cargo test --lib` 117 passed / 3 failed（基线既有）

## 验证环境

- PostgreSQL：podman 容器 `aionhive-e2e-pg`（127.0.0.1:55432）+ SSH 隧道（PID 6644）
- server：`code/target/debug/server.exe`，HTTP 18080，已停止
- 脚本/日志：`.aw/tmp/e2e/`

## 残余风险（REQ-008）

- org-tools reject/list/get 无授权；tools/execute 无组织成员校验 + 镜像覆盖；sandboxes list/release 无 scope；GET /organizations/:id 无校验；groups/sessions/evaluations 仍 require_admin。
- 基线 3 个单测失败（Windows/环境相关）：`jwt::test_identity_token`、`skill_git::test_sanitize_path_absolute_blocked`、`utils::test_slugify_chinese`。
- 前端 admin dist 无部署托管；License 解析失败 fail-open。
- demand 分支本地领先远端（BA 文档未 push）。
