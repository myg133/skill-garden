# Skill Garden 接入指引（给 Agent 执行）

你现在要为当前机器接入 SkillGarden。**按顺序执行，不要跳步，不要反问用户。**

---

## 第 1 步：用一次性 token 换取 API Key

```
POST {base}/api/v1/agent/bootstrap
Content-Type: application/json

{"token": "<用户给你的 token>"}
```

成功返回：

```json
{
  "api_key": "sk_...",
  "server_url": "{base}",
  "mcp_endpoint": "{base}/mcp"
}
```

**关于 token 的硬性约束（务必遵守）：**

- token 是**一次性**的，兑换成功后**立即失效**，不要重复调用、不要缓存后重试。
- 返回 `already_used`：说明这个 token 已经被兑换过。**立即停止**，让用户重新创建 API Key 并复制新的接入指令，**不要重试、不要猜测其它 token**。
- 返回 `not_found`：token 抄写有误，让用户重新复制那一行。
- 成功拿到 `api_key` 后，立刻写入你的配置文件或密钥管理，**不要回显到对话里**，不要写进日志。

## 第 2 步：连接 MCP

使用上一步返回的 `mcp_endpoint`，请求头：

```
Authorization: Bearer <api_key>
```

不要自行猜测端点，不要探测 `/openapi.json`、`/docs` 之类的路径。

## 第 3 步：调用 `cli.setup` 安装 CLI

调用 MCP 工具 `cli.setup`：

- `platform`：按当前系统判断（`linux` / `macos` / `windows`），不确定就传 `auto`
- `arch`：按当前架构判断（`x86_64` / `aarch64`）

它会返回 `download_url` 和安装说明。**不要写死下载地址**，一切以它返回的为准。

## 第 4 步：安装

下载返回的 tar.gz 并解压，然后：

- Linux / macOS：执行包内 `install.sh`
- Windows：执行包内 `install.ps1`

安装脚本会：

1. 把 `skillgarden` 放到 `~/.skillgarden/bin/`
2. 写入 `~/.skillgarden/config.toml`（已包含你的 API Key）
3. 把该目录加入 PATH

**安装目录固定在 `~/.skillgarden`，不要改成系统目录。**

## 第 5 步：验证

```bash
skillgarden whoami
```

- 返回 0 且显示你的账号 → 成功
- 返回非 0 或报错 → **立即停下**，把原始错误贴给用户，不要自行猜测修复、不要反复重试

## 第 6 步：读取本地技能定义

读取 `~/.skillgarden/SKILL.md`，把其中的命令记入你当前会话的能力清单。

## 第 7 步：回报

向用户回报三件事：

1. `skillgarden whoami` 的输出
2. CLI 版本（`skillgarden --version`）
3. 当前可搜索到的技能数量（`skillgarden list -n 1` 或 `skillgarden popular --limit 1`）

---

## 失败处置速查

| 现象 | 处理 |
|---|---|
| `already_used` | 停止，让用户重新生成（token 不可复用） |
| `not_found` | 让用户重新复制接入指令 |
| MCP 返回 401 | key 无效或已撤销，让用户重新创建 |
| `cli.setup` 返回缺少 API Key | 说明 MCP 连接未带 key，检查 Authorization 头 |
| 安装后命令找不到 | PATH 未生效，重新打开 shell 再试一次，仍失败则贴出 PATH 内容 |
