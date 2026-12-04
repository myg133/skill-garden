# 验收标准：REQ-012 P0（上传 panic + 审批一致性）

### AC-001: ZIP 上传不再 panic
- **前置条件**: 合法 Skill ZIP（SKILL.md + 文件），调用者具备创建权限
- **测试步骤**: 1. `POST /api/v1/skills/upload` 预览/确认 2. 观察响应与服务日志
- **预期结果**: 无 `Cannot start a runtime from within a runtime` panic；成功返回 `skill_id/version/commit`，DB 状态 `pending_review`，Git 仓库有 commit 无 tag
- **类型**: 功能/回归

### AC-002: 上传的库调用链稳定
- **前置条件**: 版本号解析、重复版本、更新上传（已有同名 Skill）
- **测试步骤**: 依次上传两个版本；重复同版本
- **预期结果**: 版本号正确递增；重复版本返回明确错误；无 panic
- **类型**: 功能

### AC-003: 审批成功顺序
- **前置条件**: `pending_review` Skill 且 Git 仓库存在
- **测试步骤**: `POST /api/v1/skills/:id/approve`
- **预期结果**: 先完成 Git tag 与 `skill_versions` 记录，最后置 `approved`；返回 200；tag/tarball/版本记录齐全
- **类型**: 功能

### AC-004: 审批失败不半提交
- **前置条件**: `pending_review` Skill，但 Git 仓库不可用/打 tag 失败
- **测试步骤**: 调用 approve；恢复仓库后重试
- **预期结果**: 首次返回错误且 `status` 仍为 `pending_review`、无 `skill_versions` 记录、无残留 tag；恢复后重试成功
- **类型**: 一致性

### AC-005: 同类的回退接口不 panic
- **前置条件**: `rollback_version_commit_only` 被 async handler 调用
- **测试步骤**: `POST /api/v1/skills/:name/rollback`
- **预期结果**: 不再因 `Handle::block_on` panic；行为与既有语义一致（生成新 commit、待审核）
- **类型**: 回归

### AC-006: 构建与测试
- **前置条件**: 无
- **测试步骤**: `cargo check --all-targets`；`cargo test --lib`；`cargo test --test integration`；`scripts/ci.sh --full`（服务停止时）
- **预期结果**: 全部通过
- **类型**: 回归

### AC-007: 回退版本可审批 / 重复审批幂等
- **前置条件**: 回退产生的 `pending_review` Skill（`skill_versions` 已有 tag=NULL 行）；已存在合法 tag 的版本重复 submit/approve
- **测试步骤**: 1. approve 回退版本 2. 同一版本再次 approve 3. 两个 approve 并发（可选）
- **预期结果**: 回退版本可成功 approved 并补写 tag；重复 approve 不删除/覆盖既有合法 tag；并发时仅一个状态迁移成功且不误删共享 tag/version
- **类型**: 一致性

