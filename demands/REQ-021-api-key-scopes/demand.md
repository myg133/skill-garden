# 需求：API Key scopes 与 rate_limit 执行

- **REQ**: REQ-021
- **优先级**: P1
- **状态**: 已就绪
- **来源**: 闭环推演 P1-6

## 背景

`api_keys.scopes` 与 `rate_limit` 只存储不执行，Key 无法限制为只读/仅安装，也无法按 Key 限流。

## 目标

1. 定义 scope 语义（建议）：
   - `skills:read`：search/list/info/versions/install；
   - `skills:write`：create/update；
   - `tools:execute`：tools.list/execute/platform.execute；
   - 空 scopes 保持向后兼容 = 全部允许。
2. MCP 与 REST（API Key 认证的请求）统一检查；缺失 scope → 403/JSON-RPC error。
3. `rate_limit` 执行：按 API Key 计数（建议每分钟；若字段语义为每小时需文档化），超限 429 / JSON-RPC error；进程内实现可接受，重启清零。
4. 不改变 JWT 用户登录权限。
5. `.env`/docs 与 Key 创建接口说明 scope 取值。

## 验收

- 只读 Key 调 create/update/execute 被拒；search/install 允许。
- `tools:execute` Key 才能执行工具。
- 超限请求 429；不同 Key 互不影响。
- 空 scopes 旧 Key 行为不变。
- `cargo test`、CI full、临时 DB HTTP/MCP E2E。
