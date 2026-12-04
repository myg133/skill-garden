# CI 使用说明

本仓库提供两层 CI：

| 层 | 入口 | 说明 |
| --- | --- | --- |
| 本地 / 通用 | `scripts/ci.sh` | 与平台无关的流水线，Git Bash、Linux、macOS 可用 |
| GitHub Actions | `.github/workflows/ci.yml` | backend（ubuntu）+ frontend（Node 20）两个 job |

## 1. 本地流水线 `scripts/ci.sh`

从仓库根目录执行：

```bash
# 完整流水线（默认）：fmt 检查、cargo check、clippy、lib/integration 测试、admin 构建
bash scripts/ci.sh --full

# 快速模式：fmt、cargo check、admin check:nav/build（不跑 clippy 与测试）
bash scripts/ci.sh --fast

# 临时跳过 fmt（合并前验证其余阶段，或仓库存在已知 fmt 差异时）
bash scripts/ci.sh --full --no-fmt

# 追加安全 E2E（需要先按第 2 节准备 Postgres 与 server）
E2E_BASE_URL=http://127.0.0.1:18080 bash scripts/ci.sh --full --with-e2e
```

阶段与行为：

- `--full`（默认）
  1. `cargo fmt --all -- --check`
  2. `cargo check --all-targets`
  3. `cargo clippy --all-targets`（仅 error 阻断，warning 不失败）
  4. `cargo test --lib`
  5. `cargo test --test integration`
  6. admin：`node_modules` 不存在时先 `npm ci`，然后 `npm run check:nav`、`npm run build`
- `--fast`：1、2、6，跳过 clippy 与 Rust 测试。
- `--no-fmt`：跳过第 1 步，可与任一模式组合。
- `--with-e2e`：其它阶段完成后执行
  `deno run --allow-net --allow-env tests/e2e/security_e2e.ts --verify`；
  未设置 `E2E_BASE_URL` 或缺少 `deno` 时直接以非 0 退出。

脚本启用 `set -euo pipefail`，任一阶段失败立即非 0 退出，并打印失败阶段名。`--fast` 与 `--full` 互斥。

## 2. E2E 前置条件

安全 E2E（`tests/e2e/security_e2e.ts`）会注册真实用户、组织与 Skill，必须有可用的
PostgreSQL 与已启动的 server。

1. 启动 PostgreSQL（示例）：

   ```bash
   docker run -d --name skillgarden-ci-pg \
     -e POSTGRES_PASSWORD=postgres \
     -e POSTGRES_DB=skillgarden \
     -p 5432:5432 \
     postgres:16-alpine
   ```

2. 启动 server（首次启动自动执行迁移并 seed 管理员）：

   ```bash
   export DATABASE_URL="postgres://postgres:postgres@127.0.0.1:5432/skillgarden"
   export SKILLGARDEN_HTTP_PORT=18080
   export SKILLGARDEN_JWT_SECRET="local-ci-secret-do-not-use-in-prod"
   export SKILLGARDEN_TENANT_MODE=saas
   export SKILLGARDEN_SELF_SERVICE_TENANT=true
   export SKILLGARDEN_MAX_TENANTS_PER_USER=1
   export SKILLGARDEN_TENANT_APPROVAL_REQUIRED=false
   unset SKILLGARDEN_PASSWORD_RESET_WEBHOOK

   cargo run --bin server
   # 或：cargo build --bin server && ./target/debug/server
   ```

3. 等待健康检查通过：

   ```bash
   curl -fsS http://127.0.0.1:18080/health
   ```

4. 运行 E2E：

   ```bash
   E2E_BASE_URL=http://127.0.0.1:18080 \
     deno run --allow-net --allow-env tests/e2e/security_e2e.ts --verify

   # 仅做类型检查（无需 server）
   deno check tests/e2e/security_e2e.ts
   ```

脚本每次使用唯一 nonce 生成用户名/组织/Skill，可对同一数据库重复执行。`--verify`
要求修复后的行为（如 403、无 `reset_token`），任一 FAIL 退出码为 1；`--baseline`
用于记录未修复版本的预期失败，始终退出 0。

## 3. GitHub Actions

工作流文件：`.github/workflows/ci.yml`。

- `backend`：ubuntu-latest，安装 Rust（stable + rustfmt/clippy）、Node 20 与
  `pkg-config libssl-dev`，执行 `bash scripts/ci.sh --full`。
- `frontend`：ubuntu-latest + Node 20（npm 缓存），执行
  `npm ci && npm run check:nav && npm run build`（工作目录 `admin/`）。
- Admin 构建产物位于 `admin/dist`。`server` 启动时仅当该目录存在**且包含
  `index.html`** 时才托管 SPA（`/`、静态资源、history fallback 到
  `index.html`）；可用 `SKILLGARDEN_ADMIN_DIST` 指定其他目录（相对路径按 CWD
  解析），目录缺失则打印 warn 并跳过，不影响 API/MCP 行为。该变量为空或纯
  空白时视为显式关闭静态托管，绝不会因空串托管 CWD。

触发条件：push 到 `develop` / `main`、所有 pull request、手动
`workflow_dispatch`。当前仓库尚未接入 GitHub Actions 服务；推送后需在仓库
**Settings → Actions → General** 确认 Actions 已启用，首次运行才会出现在 Actions 页。

## 4. 已知基线

- **fmt**：本次改动前仓库已存在 9 个文件的 fmt 差异：
  `src/api/handlers/skills.rs`、`src/api/handlers/workflow.rs`、`src/api/models.rs`、
  `src/db/migrations.rs`、`src/db/migrations_tests.rs`、
  `src/db/repositories/tenant_role_assignment.rs`、`src/models/skill_policy.rs`、
  `src/services/permission.rs`、`src/services/registry.rs`。为不干扰并行
  worktree，REQ-011 未执行全仓 `cargo fmt`；合并前收尾统一格式化，届时移除
  `--no-fmt` 即可通过。
- **cargo test --lib**：REQ-011 修复了原有 3 个失败用例
  （`api::jwt::tests::test_identity_token`、`skill_git::tests::test_sanitize_path_absolute_blocked`、
  `utils::tests::test_slugify_chinese`），当前应为 0 failed。
- **clippy**：历史 warning 不阻断流水线；新增 error 级问题会失败。
