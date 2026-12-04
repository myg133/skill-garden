# 需求：Agent 隔离与创建链路闭环

- **REQ**: REQ-018
- **优先级**: P0
- **状态**: 已就绪
- **来源**: 闭环推演 P0-1/2/3

## 范围

1. MCP `tools.execute`：
   - 认证上下文绑定的 `org_id` 优先；`args.org_id` 与之不一致 → 拒绝。
   - 无绑定 org 时，调用者必须是目标 org 成员（`permission.is_org_member` 或等价），否则拒绝。
2. MCP `evaluate_skill`：
   - 评价主体使用认证身份（identity/agent），忽略或拒绝与认证不符的 `args.agent_id`。
   - 无 identity → 拒绝。
3. 无 Git 仓库 Skill 的审批：
   - REST `POST /skills` 或 MCP `skills.create` 创建的 Skill 没有 `.git`；`approve_skill_handler` 与 `admin_publish_skill_handler` 需在 tag 前初始化仓库（写 `SKILL.md`/content + commit），使审批/发布成功。
   - 已有仓库行为不变。

## 验收

- 跨组织 `tools.execute` 403/JSON-RPC error；同组织成功；args 覆盖认证 org 被拒。
- 伪造 agent_id 的评价被拒；正常评价写入认证主体。
- 无仓库 Skill approve/admin publish 成功，产生 commit/tag/version；重复操作幂等。
- `cargo test --lib`、`cargo test --test integration`、真实临时 DB HTTP/MCP 验证。
