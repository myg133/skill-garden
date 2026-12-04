# REQ 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ |
| **标题** | 市场状态变更同步搜索索引 |
| **状态** | 已完成 |
| **合并** | develop 227f553 |
| **Worktree** | 已回收 |

## 验证

approve/delist/relist/admin publish/unpublish 后同进程搜索即时可见/消失；回归 46 条。残余：submit-review 对已发布 Skill 的旧索引未清理（边界）。

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已完成 | 实现、QA/E2E、合并并推送（含 CI full） |
