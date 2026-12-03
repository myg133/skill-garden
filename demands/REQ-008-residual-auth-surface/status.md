# REQ-008 状态

| 属性 | 值 |
|------|---|
| **REQ** | REQ-008 |
| **标题** | 残余无授权/跨租户端点收口（评审高危 #2 余波 + #5） |
| **状态** | 已就绪（待排期） |
| **创建日期** | 2026-12-04 |
| **优先级** | P0 |
| **分配给** | 待分配 |
| **Worktree** | —（尚未创建） |
| **分支** | — |

## 状态历史

| 日期 | 状态 | 说明 |
|------|------|------|
| 2026-12-04 | 已就绪 | 由 REQ-006 QA 复审残余清单整理；待用户确认后排期 |

## 范围（详见 demand.md）

- org-tools reject/list/get 无授权、delete 用 require_admin
- tools/execute 无组织成员校验 + docker_image 覆盖；execute-platform 无门控
- sandboxes 用户态 list/release 无 scope；/admin/sandboxes* 仍 require_admin
- GET /organizations/:id 无组织校验
- groups 全部、group_members list、sessions 全局管理员判定、evaluations list/get

## 备注

- 这些问题均为 REQ-005/006/007 之前的存量；主提权链已在 REQ-006 关闭。
- 建议作为下一个迭代第一批处理，并补对应 E2E 用例。
