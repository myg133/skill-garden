# 验收标准：CI 骨架与绿色基线

### AC-001: 单测基线变绿
- **前置条件**: 无
- **测试步骤**: `cargo test --lib`
- **预期结果**: 全部通过（0 failed）；`sanitize_path` 在 Windows 下拒绝 `/etc/passwd`、`C:\x`、`\\server\share`；中文 slug 断言与实现一致
- **类型**: 回归/安全

### AC-002: 本地 CI 脚本
- **前置条件**: Rust/Node 环境
- **测试步骤**: `bash scripts/ci.sh --fast`；`bash scripts/ci.sh --full`
- **预期结果**: 退出码 0；输出各阶段名称；缺 node_modules 时自动 `npm ci`；`--with-e2e` 未设 `E2E_BASE_URL` 时明确报错
- **类型**: 功能

### AC-003: 工作流文件
- **前置条件**: 无
- **测试步骤**: 检查 `.github/workflows/ci.yml` 语法（YAML 解析）
- **预期结果**: 可解析；包含 backend/frontend 两个 job；后端 job 调用 `scripts/ci.sh --full`
- **类型**: 配置

### AC-004: E2E 入库
- **前置条件**: 无
- **测试步骤**: `deno check tests/e2e/security_e2e.ts`；检查 `E2E_BASE_URL` 使用
- **预期结果**: 通过；脚本不依赖 `.aw/` 临时目录；无硬编码本机路径
- **类型**: 回归

### AC-005: 文档
- **前置条件**: 无
- **测试步骤**: 阅读 `docs/CI.md`
- **预期结果**: 覆盖本地运行、E2E 环境、Actions 启用、基线说明
- **类型**: 文档

### AC-006: 不越界
- **前置条件**: 无
- **测试步骤**: `git diff --stat`
- **预期结果**: 仅测试/脚本/CI 文档/必要的 sanitize_path 修复；不改业务行为
- **类型**: 回归
