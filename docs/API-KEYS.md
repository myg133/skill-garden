# API Key 与 Scope

本文说明 REST API 中 API Key 的认证方式、scope 语义、限流行为，以及各接口所需的 scope。

> JWT 登录用户（浏览器 / 用户 token）不经过 API Key scope 校验，行为与之前一致；
> scope 与限流仅作用于以 `sk_` 开头的 API Key。

---

## 1. 认证

请求头携带 API Key：

```http
Authorization: Bearer sk_xxxxxxxxxxxxxxxx
```

服务端根据 Key 哈希查找记录，校验状态（active）、过期时间与关联 identity 的状态，
然后构建请求上下文。API Key 关联的 identity 决定其 RBAC 权限（如组织成员、市场管理员），
scope 只能进一步收窄可调用的接口范围，不能放大 RBAC 权限。

API Key 可通过以下接口创建：

| 接口 | 说明 |
|------|------|
| `POST /api/v1/api-keys` | 用户自服务创建，`identity_id` 取自当前登录用户 |
| `POST /api/v1/admin/api-keys` | 管理员为指定 identity 创建 |

创建时字段：

| 字段 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `name` | string? | `null` | 用途备注 |
| `organization_id` | uuid? | `null` | 关联组织；影响组织范围的 Skill / 工具操作 |
| `scopes` | string[] | `[]` | 权限范围，见下文；空数组为兼容行为 |
| `rate_limit` | int | `1000` | 每分钟请求上限，`0` 表示不限制 |
| `expires_at` | RFC 3339? | `null` | 过期时间，空表示不过期 |

---

## 2. Scope 取值与语义

| Scope | 语义 |
|-------|------|
| `skills:read` | 读取 Skill / 版本 / 文件 / 市场列表 / 个人 Skill 列表 |
| `skills:write` | 创建、更新、删除 Skill；上传/预览/确认；审核流转、发布、回滚；市场作者动作；Skill 分组关联；GitLab 同步；管理端 Skill / 市场操作 |
| `tools:execute` | 执行工具：`POST /api/v1/tools/execute`、`POST /api/v1/tools/execute-platform` 及对应 MCP 工具 |

规则：

- **精确匹配**：scope 逐字符串比较，`skills:write` 不隐含 `skills:read`，也不接受前缀或超集写法。
- **相互独立**：只读 Key 可以读取但不能修改；只写 Key 不能读取。需要读写时请同时授予两个 scope。
- **RBAC 仍然生效**：具备 scope 只代表“允许调用该类接口”，具体资源是否可操作仍由 identity 的角色/权限决定
  （例如删除他人 Skill 需要管理员权限，市场审核需要市场管理员或审核员身份）。
- **管理端接口**：`/api/v1/admin/skills/*`、`/api/v1/admin/marketplace/*` 除管理员身份外还要求 `skills:write`；
  `GET /api/v1/admin/marketplace/stats` 同样要求 `skills:write`（管理端整体视为写操作域）。
- **不影响 JWT**：用户登录 token 不走 scope 校验。

### 2.1 空 scopes（兼容行为）

历史 API Key 的 `scopes` 为 `[]`。为保持兼容，空数组表示**允许全部 scope**（仍受 RBAC 约束）。
新建 Key 时若不传 `scopes` 也会得到空数组，因此建议显式传入所需 scope，遵循最小权限原则。

---

## 3. 限流（rate_limit）

- 单位：**每分钟请求数**，按 API Key 独立计数（滑动窗口约 60 秒）。
- `rate_limit = 0`：不限制。负数在加载时按 `0` 处理。
- 超过上限返回 `429 Too Many Requests`，响应体提示 `API key rate limit exceeded: N requests/minute`。
- 仅统计 API Key 请求；JWT 用户不计数、不限制。
- 计数在认证阶段完成，被 scope 拒绝的请求同样计入。

---

## 4. 接口与 Scope 对照

### 4.1 `skills:read`

| 方法 | 路径 |
|------|------|
| GET | `/api/v1/skills` |
| GET | `/api/v1/skills/:id` |
| GET | `/api/v1/skills/:id/stats` |
| GET | `/api/v1/skills/:id/files` |
| GET | `/api/v1/skills/:id/files/*path` |
| GET | `/api/v1/skills/:id/groups` |
| GET | `/api/v1/skills/:name/versions` |
| GET | `/api/v1/skills/:name/versions/diff` |
| GET | `/api/v1/skills/:name/tags` |
| GET | `/api/v1/skills/:name/remote` |
| GET | `/api/v1/my-skills` |
| GET | `/api/v1/marketplace` |
| GET | `/api/v1/orgs/:slug/skills` |
| GET | `/api/v1/orgs/:slug/groups/:group_id/skills` |

### 4.2 `skills:write`

| 方法 | 路径 |
|------|------|
| POST / PUT / DELETE | `/api/v1/skills`、`/api/v1/skills/:id` |
| POST | `/api/v1/skills/upload` |
| POST | `/api/v1/skills/upload/preview` |
| GET | `/api/v1/skills/upload/preview/:preview_id/files/*path`（上传暂存，归入写流程） |
| POST | `/api/v1/skills/upload/preview/:preview_id/confirm` |
| POST | `/api/v1/skills/:id/submit-review` |
| POST | `/api/v1/skills/:id/approve` |
| POST | `/api/v1/skills/:id/reject` |
| POST | `/api/v1/skills/:id/publish` |
| POST | `/api/v1/skills/:id/submit-to-marketplace` |
| POST | `/api/v1/skills/:id/request-delist` |
| POST | `/api/v1/skills/:id/cancel-update` |
| POST | `/api/v1/skills/:id/groups` |
| DELETE | `/api/v1/skills/:id/groups/:group_id` |
| POST | `/api/v1/orgs/:slug/skills` |
| POST | `/api/v1/orgs/:slug/groups/:group_id/skills` |
| DELETE | `/api/v1/orgs/:slug/groups/:group_id/skills/:skill_id` |
| POST | `/api/v1/skills/:name/rollback` |
| POST | `/api/v1/skills/:name/sync` |
| POST | `/api/v1/skills/:name/clone` |
| POST | `/api/v1/admin/skills/:id/publish`、`/api/v1/admin/skills/:id/unpublish` |
| GET | `/api/v1/admin/skills/gitlab-sync` |
| POST | `/api/v1/admin/marketplace/:id/approve`、`reject`、`relist`、`delist`、`approve-delist`、`reject-delist`、`approve-update`、`reject-update` |
| GET | `/api/v1/admin/marketplace/stats` |

### 4.3 `tools:execute`

| 方法 | 路径 |
|------|------|
| POST | `/api/v1/tools/execute` |
| POST | `/api/v1/tools/execute-platform` |

MCP 传输（stdio / HTTP+SSE）对 `skills.*` 与 `tools.*` 方法使用同一组 scope 常量。

### 4.4 未纳入 scope 校验的接口

- 认证类：`/api/v1/auth/*`
- 用户 / 组织 / 租户 / Group / 角色 / API Key 管理：依靠 JWT 与 RBAC
- 下载接口：使用一次性下载 token，不使用 API Key scope
- Webhook：使用独立签名/密钥校验

---

## 5. 示例

创建只读 Key：

```bash
curl -X POST http://localhost:8080/api/v1/api-keys \
  -H "Authorization: Bearer <用户 JWT>" \
  -H "Content-Type: application/json" \
  -d '{"name":"ci-readonly","scopes":["skills:read"],"rate_limit":120}'
```

用该 Key 读取 Skill 列表（成功）：

```bash
curl http://localhost:8080/api/v1/skills \
  -H "Authorization: Bearer sk_xxxxxxxx"
```

用该 Key 删除 Skill（403，缺少 `skills:write`）：

```bash
curl -X DELETE http://localhost:8080/api/v1/skills/<id> \
  -H "Authorization: Bearer sk_xxxxxxxx"
# {"error":"API key is missing required scope: skills:write"}
```
