# 需求：清理 develop 双树并回收游离 License 功能

- **需求编号**: REQ-004
- **优先级**: P1
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **关联**: 迁移提交 45e6e55；游离功能提交 a0acf6a（REQ-003 Phase 2 Stage 4）

## 需求描述

### 背景

develop 分支同时包含两套完整项目树：

- 根目录 `src/ admin/ docs/ tests/ ...`（持续演进，当前主树）
- 嵌套 `code/`（迁移时留下的整树副本，306 个跟踪文件，已停止演进）

两份已分叉：嵌套副本独有 `src/services/license.rs`（file-based License 配额）与其 `TenantService::count`、`create_tenant_handler` 配额校验；根树独有 041/042 迁移、org_join_request、i18n/前端修复等。

后果：构建与检索对象歧义、License 功能实际未进入编译、仓库体积与 review 噪声翻倍。

### 目标

1. 删除嵌套 `code/` 目录，develop 只保留一套项目树。
2. 在删除前，把唯一游离产物合并回根树：
   - `LicenseService`（读取 `AION_HIVE_LICENSE_FILE`，校验 max_tenants）
   - `TenantService::count` / `TenantRepository::count`
   - `create_tenant_handler` 的租户配额校验（SaaS 与企业模式均生效）
3. 保持现有企业模式（admin_email 必填、tenant_admin 分配）与 SaaS 模式行为不变。

### 非目标

- 不改动前端 `admin/`。
- 不推送远端（本地合并后由人工确认 push）。
- 不重构 License 数据库仓储（`models/license.rs`、`repositories/licenses.rs`）。

### 范围

- 分支：`feature/REQ-004` → `develop`
- 允许写：`feature-REQ-004` worktree

### 风险

- 合并时遗漏嵌套副本中的其他唯一内容（已核对：仅 `license.rs` 与 `.zread` wiki；wiki 已备份）。
- 配额校验插入位置影响企业模式行为。
- 环境变量名不一致：旧实现读 `LICENSE_FILE`，`.env.example` 文档为 `AION_HIVE_LICENSE_FILE`。

### 验收

见 `acceptance.md`。
