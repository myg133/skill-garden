# 需求：CI 骨架与绿色基线

- **需求编号**: REQ-011
- **优先级**: P1
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: 工程基座建议；当前无 CI 服务

## 背景

仓库没有 CI 配置，`cargo test --lib` 有 3 个长期失败，前端只有 `check:nav`/`build` 手工跑。需要一个**本地可执行、可被任意 CI 调用**的门禁脚本，并让基线变绿。

## 目标

1. 修复 3 个基线失败（跨平台正确性优先，不掩盖）：
   - `skill_git::sanitize_path`：Windows 下 `/etc/passwd` 被放行 → 改为跨平台拒绝绝对/根路径（安全修复）。
   - `utils::slugify` 中文用例：明确 slug 策略后修实现或断言。
   - `api::jwt::tests::test_identity_token`：与当前 identity token 语义（UserLogin）对齐。
2. 新增 `scripts/ci.sh`（bash，Windows Git Bash 可用）：
   - 默认 `--full`：fmt check、`cargo check --all-targets`、clippy（仅 error 阻断）、`cargo test --lib`、`cargo test --test integration`、admin `npm ci` + `check:nav` + `build`。
   - `--fast`：fmt/check/check:nav/build。
   - `--with-e2e`：要求 `E2E_BASE_URL`，运行 `tests/e2e/security_e2e.ts`。
3. 新增 `.github/workflows/ci.yml`（即使当前无 CI 服务，启用后即可用；也可作为其他 CI 的参考）。
4. 把 `.aw/tmp/e2e/security-e2e.ts` 提升为仓库内 `tests/e2e/security_e2e.ts`，改为 `E2E_BASE_URL` 驱动、可重复运行；`deno check` 通过。
5. 新增 `docs/CI.md`：本地门禁、E2E 前置（Postgres/server）、GitHub Actions 启用说明、已知基线。
6. 不执行全仓 `cargo fmt`（与并行 REQ 冲突）；合并完成后由收尾提交统一格式化。

## 非目标

- 不引入 SaaS CI 依赖、不配置密钥/部署流水线。
- 不改业务逻辑（sanitize_path 属安全修复）。

## 验收

见 `acceptance.md`。
