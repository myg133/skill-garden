# 需求：License fail-closed 与配额执行

- **需求编号**: REQ-013（REQ-012 P1 切片）
- **优先级**: P1
- **状态**: 已就绪
- **创建日期**: 2026-12-04

## 背景

`AION_HIVE_LICENSE_FILE` 已配置但文件缺失/JSON 非法时，`LicenseService` 静默返回未配置 → 配额 fail-open，无告警。且仅 `max_tenants` 生效，`max_users/max_organizations/max_skills` 未定义/未执行。

## 目标

1. `LicenseFile` 增加 `max_users`、`max_organizations`、`max_skills`。
2. **Fail-closed**：环境变量已设置但文件读取/解析失败时，服务记录配置错误；所有配额检查返回“配置无效”，写操作返回 503，并记录 error 日志（不泄露文件内容）。
3. 执行配额（全局计数）：
   - 租户创建：`max_tenants`（已有）。
   - 组织创建：`max_organizations`。
   - Skill 创建与上传确认：`max_skills`。
   - 用户注册：`max_users`。
4. 未配置 License 时行为完全不变。
5. 更新 `.env.example` 的 license 示例与错误语义说明。

## 非目标

- 不做按租户配额（DB licenses 表）。
- 不改计费/续期。

## 验收

见 `acceptance.md`。
