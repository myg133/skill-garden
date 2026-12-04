# REQ-011 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-011 |
| **标题** | CI 骨架与绿色基线 |
| **状态** | 已验证（已合并；CI full 复跑中） |
| **创建日期** | 2026-12-04 |
| **优先级** | P1 |
| **分配给** | DevReq011 / QaReq011 |
| **Worktree** | feature-REQ-011 |
| **分支** | feature/REQ-011（已合并） |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 无 CI 服务，采用“本地脚本为事实源 + 可选 Actions 工作流” |
| 2026-12-04 | 开发中 | 07d14bd：3 个测试修复、scripts/ci.sh、workflow、E2E 入库、docs/CI.md |
| 2026-12-04 | 已验证 | QA PASS；`--full --no-fmt` 绿；`cargo test --lib` 130/0 |
| 2026-12-04 | 已合并 | develop 0cae95f |
| 2026-12-04 | 收尾 | c38f8dd 统一 rustfmt（10 文件）；`scripts/ci.sh --full` 全绿待确认 |

## 交付

- `scripts/ci.sh`：`--full`（fmt/check/clippy/lib/integration/admin build）、`--fast`、`--no-fmt`、`--with-e2e`。
- `.github/workflows/ci.yml`：backend/frontend 两 job（当前无 CI 服务，启用即用）。
- `tests/e2e/security_e2e.ts` 入库，`E2E_BASE_URL` 驱动。
- `docs/CI.md`。

## 决策记录

- `sanitize_path` 按跨平台安全语义收紧（拒绝绝对/盘符/UNC/`..`），属安全修复。
- `slugify` 采用 ASCII-only 策略（中文 → 空串）；调用方需自行回退。REST 建租户仍拼 `-uuid8`，唯一性不受影响。
- 现有 9 个文件的 fmt 差异已在合并后统一（c38f8dd）。
