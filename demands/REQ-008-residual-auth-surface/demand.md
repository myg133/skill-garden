# 需求：残余无授权/跨租户端点收口（评审高危 #2 余波 + #5）

- **需求编号**: REQ-008
- **优先级**: P0
- **状态**: 已就绪（待排期；未 claim）
- **创建日期**: 2026-12-04
- **来源**: REQ-006 QA 复审残余清单；设计评审高危 #5

## 背景

REQ-005/006/007 已关闭「JWT admin 快路径 / 自提权链 / Skill 跨租户」主路径，但 QA 复审确认仍有若干**完全无授权**或仅 `require_admin`（DB is_any_admin）的端点，tenant_admin 或任意登录用户仍可跨租户操作：

1. `POST /api/v1/org-tools/:id/reject` 完全无授权；`GET /api/v1/org-tools`、`GET /api/v1/org-tools/:id` 无授权。
2. `POST /api/v1/tools/execute` 无组织成员校验；`body.docker_image` 可覆盖 DB 中已批准的工具镜像；`/tools/execute-platform` 无权限门控。
3. `GET /api/v1/sandboxes`、`POST /api/v1/sandboxes/release` 仅需登录；`/admin/sandboxes*` 仍 `require_admin`。
4. `GET /api/v1/organizations/:id` 无租户/组织校验。
5. `groups.rs` 全部 handler 仍 `require_admin`（跨租户管理组）；`group_members.rs` list 无校验。
6. `sessions.rs` 以 `require_admin` 判全局管理员（tenant_admin 可看/结束全平台 session）。
7. `evaluations.rs` list/get 仅需登录，delete 走 `require_admin` 或创建者兜底。

## 目标

- org-tools：list/get 需组织成员；approve/reject/delete 需组织 Admin（沿工具→org 解析）。
- tools/execute：强制 `require_org_member`；忽略请求体 `docker_image`，只允许 DB 已批准实现；platform execute 单独授权。
- sandboxes：用户态 list/release 按 org 成员/调用者 scope；`/admin/sandboxes*` 改 super_admin。
- `GET /organizations/:id`：需组织成员/该租户 tenant_admin/super。
- groups：list/get/update/delete/create 按组织成员与 Admin 收口；group_members list 补校验。
- sessions：全局管理员改为 super_admin；tenant_admin 仅看本租户（或先收为仅本人）。
- evaluations：list/get 按 Skill 可见性收口；delete 维持 DB 角色 + 所有者。

## 非目标

- 前端改造（现有导航已限制入口）。
- 重写权限框架。

## 验收

待排期时补 acceptance.md。
