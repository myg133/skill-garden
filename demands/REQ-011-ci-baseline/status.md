# REQ-011 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-011 |
| **标题** | CI 骨架与绿色基线 |
| **状态** | 已完成 |
| **创建日期** | 2026-12-04 |
| **优先级** | P1 |
| **分配给** | DevReq011 / QaReq011 |
| **Worktree** | feature-REQ-011（已回收） |
| **分支** | feature/REQ-011（已合并并推送） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 无 CI 服务，本地脚本为事实源 + 可选 Actions |
| 2026-12-04 | 开发中 | 07d14bd：测试修复、scripts/ci.sh、workflow、E2E 入库、docs |
| 2026-12-04 | 已验证 | QA PASS；`--full --no-fmt` 绿 |
| 2026-12-04 | 已合并 | develop 0cae95f |
| 2026-12-04 | 收尾 | c38f8dd 统一 rustfmt（10 文件） |
| 2026-12-04 | 已完成 | 本机 `bash scripts/ci.sh --full` 全绿；已推送 6681454 |

## 交付

- `scripts/ci.sh`（full/fast/no-fmt/with-e2e）、`.github/workflows/ci.yml`、`docs/CI.md`。
- `tests/e2e/security_e2e.ts` 入库（第二轮已扩展至 46 条用例）。
- `cargo test --lib` 130/0；3 个历史失败修复（sanitize_path 安全加固、slug ASCII-only、jwt 断言）。

## 注意

- Windows 下本地 `server.exe` 正在运行时，`cargo test` 无法覆盖二进制（os error 5）；跑 CI 前先停本地服务，或使用独立 target。
- GitHub Actions 当前未启用；工作流文件已就绪。
- clippy 仅阻断 error，存量 warning 未清。
