---
name: skillgarden
description: "Use SkillGarden to discover, inspect, install, create, and publish agent skills through its MCP server or CLI. Trigger when the user asks about the skill marketplace, installing a skill, publishing a skill, creating a SKILL.md, or SkillGarden authentication."
version: 1.0.0
tags:
  - skillgarden
  - marketplace
  - mcp
  - skills
---

# SkillGarden

SkillGarden 是企业技能市场。Agent 通过 MCP 或 CLI 发现、检查、安装、创建和发布 Skill。

## 何时使用

- 用户问「技能市场里有什么」「找一个做 X 的 skill」
- 用户要安装、更新、发布或创建 skill
- MCP 返回鉴权错误，需要判断该用匿名读还是 API Key
- 需要解释 SKILL.md、版本、可见性或安装目录

普通编码任务不需要加载本 skill。

## 连接与鉴权

MCP endpoint 形如：

```text
https://<host>/mcp
```

OMP / Cherry Studio 配置：

```json
{
  "mcpServers": {
    "skillgarden": {
      "type": "http",
      "url": "https://<host>/mcp",
      "headers": {
        "Authorization": "Bearer sk_xxx"
      },
      "timeout": 120000
    }
  }
}
```

`Authorization` 是 API Key，不是 JWT。API Key 在 SkillGarden 后台创建。

### 匿名可读

以下工具不需要 API Key，只返回已发布的 Marketplace Skill：

- `skills.list`
- `skills.search`
- `skills.info`
- `skills.versions`
- `skills.popular`

### 需要 API Key

- `skills.create`
- `skills.update`
- `skills.install`
- `skills.stats`
- `session.info` / `session.declare`
- `tools.list` / `tools.execute` / `tools.platform.execute`

鉴权失败时向用户要 API Key，不要探测 `/openapi.json`、`/docs` 或无关目录。

## 工具地图

| 工具 | 用途 |
|---|---|
| `skills.list` | 分页浏览市场技能；返回 `skills/total/limit/offset` |
| `skills.search` | 按 query/tags 搜索；返回 `skill_id` 和 score |
| `skills.info` | 读取技能详情和 SKILL.md |
| `skills.versions` | 列出同名技能的所有版本 |
| `skills.popular` | 按安装数排序；返回裸数组 |
| `skills.stats` | 成功率、置信度、评估次数（需 Key） |
| `skills.install` | 生成 300 秒有效下载链接（需 Key） |
| `skills.create` | 创建只含 SKILL.md 的技能（需 Key） |
| `skills.update` | 更新描述、标签、内容或工具（需 Key） |

## 工作流：发现技能

1. `skills.search` 或 `skills.list`。
2. 对候选调用 `skills.info`。
3. 有 API Key 时用 `skills.stats` 看质量和成功率。
4. 把 `skill_id`、版本、用途和限制告诉用户，再决定是否安装。

`skills.search` 返回的是 `skill_id`，不是完整元数据；需要名称和描述时继续调用 `skills.info`。

## 工作流：安装技能

1. 调用 `skills.install`，传 `skill_id`。
2. 在 300 秒内下载返回的签名 URL。
3. 解压 tar.gz，得到一个以技能名命名的目录。
4. 把整个目录移动到 Agent 的 skills 目录，例如 `~/.agents/skills/`。
5. 确认目录内有 `SKILL.md`。

不要只把 SKILL.md 复制出来；`references/`、`scripts/` 等文件也是技能的一部分。

## 工作流：创建技能

### 只含 SKILL.md

调用 `skills.create`：

```json
{
  "name": "my-skill",
  "description": "一句话说明",
  "content": "---\nname: my-skill\ndescription: ...\n---\n\n# My Skill\n...",
  "version": "1.0.0",
  "tags": ["example"]
}
```

`content` 必须是完整 SKILL.md。`name` 使用 kebab-case。

### 带附件

需要 `references/`、`scripts/`、模板等文件时，用 REST 上传 ZIP：

```bash
curl -X POST https://<host>/api/v1/skills/upload \
  -H "Authorization: Bearer sk_xxx" \
  -F "file=@my-skill.zip" \
  -F "owner_type=user"
```

ZIP 根目录必须有 `SKILL.md`，否则上传失败。

## SKILL.md 格式

```markdown
---
name: my-skill
description: "Use when ..."
version: 1.0.0
tags:
  - example
---

# My Skill

## 何时使用
## 用法
## 限制
```

注意事项：

- `name`、`description` 必填。
- description 用单行或普通字符串；块标量 `|`/`>` 在不同客户端兼容性差。
- 版本冲突时上传会失败；先查 `skills.versions`。
- 发布/可见性由平台策略决定；创建成功不等于自动上架 Marketplace。

## 常见错误

| 错误 | 处理 |
|---|---|
| `Authentication required` | 加 `Authorization: Bearer sk_...`，或改用匿名只读工具 |
| `scope` 不足 | 换有 `skills:read/write` 或 `tools:execute` scope 的 Key |
| 下载链接过期 | 重新调用 `skills.install` |
| 版本已存在 | 提升版本号或改用 update |
| YAML description 解析失败 | 改成单行 description 后重试 |
| ZIP 缺少 SKILL.md | 确保 SKILL.md 位于 ZIP 根目录 |

## CLI

CLI 适合批量安装和脚本化操作。通过 MCP `cli.setup` 安装，或手动：

```bash
skillgarden search "query"
skillgarden list
skillgarden install <skill-id> --dir ~/.agents/skills
```

CLI 的配置文件在 `~/.skillgarden/config.toml`，包含 `server` 和 `token`。不要把 token 写进仓库。
