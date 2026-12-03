# 验收标准：修复忘记密码接口的 Token 泄漏与账号枚举

### AC-001: 响应不含 Token
- **前置条件**: 已配置/未配置 webhook 两种环境
- **测试步骤**: 1. 检查 `ForgotPasswordResponse` 定义 2. 调 `POST /api/v1/auth/forgot-password`
- **预期结果**: 响应体只有 `message`，不存在 `reset_token` 字段；代码中无任何路径把 token 写入响应
- **类型**: 安全

### AC-002: 无账号枚举
- **前置条件**: 库中不存在 `nobody@example.com`
- **测试步骤**: 分别用存在与不存在的邮箱请求
- **预期结果**: 状态码均为 200，响应体完全相同；不返回 404
- **类型**: 安全

### AC-003: 限流
- **前置条件**: 同一 key 连续请求超过窗口阈值
- **测试步骤**: 对同一邮箱重复调用
- **预期结果**: 超限后返回 429（复用 `login_rate_limiter`，key 形如 `forgot_password:{email}`）
- **类型**: 安全

### AC-004: Token 仅经 webhook 投递
- **前置条件**: 设置 `AION_HIVE_PASSWORD_RESET_WEBHOOK`
- **测试步骤**: 1. 发起请求 2. 观察 webhook 收到的 payload 3. 不设置该变量再发一次
- **预期结果**: 配置时收到 `{email, token, expires_in_minutes}` 且 5s 超时；未配置时不生成、不发送、不写日志
- **类型**: 功能

### AC-005: reset 校验不变
- **前置条件**: 持有 `password_reset` purpose 的有效/过期/错误 purpose Token
- **测试步骤**: 调 `POST /api/v1/auth/reset-password`
- **预期结果**: 仅有效且 purpose 匹配的 Token 可改密；错误/过期返回 401（Unauthorized）
- **类型**: 回归

### AC-006: 构建与回归
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`
- **预期结果**: 全部通过；`.env.example` 记录新变量
- **类型**: 回归
