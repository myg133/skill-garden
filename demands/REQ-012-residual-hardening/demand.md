# 需求：残余硬化（评价授权 / 上传崩溃 / 审批一致性 / License）

- **需求编号**: REQ-012
- **优先级**: P0/P1（见分项）
- **状态**: 已就绪（待排期）
- **创建日期**: 2026-12-04
- **来源**: REQ-008/010 残余；第二轮 E2E 发现的真实缺陷

## 范围

### P0（功能/安全缺陷）

1. **`POST /api/v1/skills/upload` panic**：E2E 实测 `src/services/skill_git.rs:225` `Cannot start a runtime from within a runtime`（async handler 内 `block_on`）。上传接口直接 500，需改 async 编排或 `spawn_blocking`。
2. **评价读取越权**：`GET /evaluations`、`GET /evaluations/:id` 仅登录即可跨 Skill/租户读取；`DELETE` 仍 `require_admin`（DB is_any_admin）或创建者兜底。需按 Skill 可见性 + 所有者收口。
3. **`GET /orgs/:slug`**：仅登录，可读任意组织元数据；与 `/organizations/:id` 的收口不一致。需组织成员/租户/ super scope（或明确公开字段白名单）。
4. **审批一致性**：REST `POST /skills/:id/approve` 在无 git 仓库时返回 500，但状态已被置为 `approved`（E2E 观察到）；需事务化/先校验后写。

### P1（一致性/运维）

5. **License fail-open**：文件缺失/JSON 非法时静默禁用配额；`max_users/max_skills` 未执行。
6. **MCP 审计/对称性**：MCP 草稿提交无 `marketplace_update_submitted` 审计；marketplace admin 绕过、API Key 无 org 场景与 REST 不一致。
7. **admin dist 无部署托管**：Rust 不 ServeDir，nginx/helm 只代理后端。
8. **组织列表分页**：非 super 分支每租户独立 limit/offset，无全局总数（无越权）。

## 非目标

- 不在本单重写市场状态机（另立 REQ-013）。

## 备注

- 第二轮 E2E 46/46 通过，上述为工作区外/用例绕过路径发现的问题。
- 上传崩溃影响新建 Skill 的正常链路，建议优先修。
