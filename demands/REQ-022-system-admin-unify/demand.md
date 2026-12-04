# 需求：is_system_admin 语义统一

- **REQ**: REQ-022
- **优先级**: P1
- **状态**: 已就绪
- **来源**: 闭环推演 P1-7

## 背景

`identities.is_system_admin` 只用于展示/登录响应，授权只查 `system_role_assignments`；管理员误以为该列可授权，且 identity 更新接口仍可改它。

## 目标（二选一，推荐 A）

A. **移除语义**：
- 登录/用户响应 `is_admin` 仅由 system/tenant roles 推导，不再读列。
- identity 创建/更新忽略或拒绝 `is_system_admin`（接口文档标注 deprecated）。
- 迁移注释标注 DEPRECATED；后续单独删除列。

B. **同步**：写该列时同时授予/撤销 super_admin，读授权时兼容两处（不推荐，增加分叉）。

## 验收

- 修改 `is_system_admin` 不影响任何授权结果。
- 超级管理员仍由 `system_role_assignments` 识别。
- 登录响应/前端管理员布局正常。
- 测试/CI full。
