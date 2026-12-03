# 需求：修复忘记密码接口的 Token 泄漏与账号枚举

- **需求编号**: REQ-005
- **优先级**: P0
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: 设计评审高危 #1（`handlers/users.rs:255-279`）

## 背景

`POST /api/v1/auth/forgot-password` 无认证、无限流，仅凭邮箱生成 60 分钟有效的 `password_reset` Token 并**直接在响应体返回**。知道任意账号（含 super_admin）邮箱即可重置密码，等于未认证的账号接管；同时邮箱不存在返回 404，可枚举账号。

## 目标

1. 响应体永不返回重置 Token。
2. 邮箱存在/不存在返回相同的状态码与文案（消除枚举）。
3. 复用现有 `login_rate_limiter` 对该接口限流。
4. Token 只在配置了投递通道时签发：新增 `AION_HIVE_PASSWORD_RESET_WEBHOOK`，命中时 POST `{email, token, expires_in_minutes}`；未配置则不签发、不落日志。
5. `reset-password` 保持现有 `verify_purpose_token(token, "password_reset")` 校验，不改变其语义。

## 非目标

- 不实现 SMTP/站内信。
- 不改前端（前端当前没有忘记密码流程）。

## 风险

- 未配置 webhook 的部署中，公开重置流程实际不可用；管理员重置走后续 REQ-006 的 super_admin 身份管理。
- webhook 配置错误时仅记录 warn，不影响响应（不向调用方泄露账号存在性）。

## 验收

见 `acceptance.md`。
