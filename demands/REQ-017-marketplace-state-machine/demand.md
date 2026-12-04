# 需求：市场状态机原子化

- **需求编号**: REQ-017
- **优先级**: P0
- **状态**: 已就绪
- **创建日期**: 2026-12-04
- **来源**: 设计评审高危 #11；生命周期梳理

## 现状（问题）

`skills.status`（内容：draft/pending_review/approved/rejected/published/archived）与 `skills.marketplace_status`（NULL/pending_review/listed/rejected/pending_delist/delisted/unlisted/pending_update）是两套并行状态，当前所有市场动作都是：

1. 读当前状态 → 代码判断；
2. 分多条无条件 UPDATE 写 `marketplace_status`、`visibility`、`pre_marketplace_visibility`、`draft_content`、`admin_unpublished`；
3. 无事务、无 `WHERE 当前状态`，并发/崩溃会产生非法迁移（如 `listed+private`、`delisted` 又被 approve）。

重复实现：直接下架（owner/admin）、审批下架、`admin_unpublish` 三套；`relist` 无审核；`pending_delist` 原因塞进 `review_comment`；`admin_unpublished` 已标记 DEPRECATED 仍在写；`unlisted` 已定义但无写入方。

## 目标

1. 单一状态迁移入口：每个动作 = 一条条件 UPDATE（或一个事务），`WHERE marketplace_status IS NOT DISTINCT FROM <expected>`；受影响行 0 → 409 Conflict。
2. 状态与副作用同一条 SQL/事务：
   - submit：保存 pre_visibility + pending_review；
   - approve/relist：listed + visibility=marketplace；
   - reject/delist/unpublish：restore pre_visibility；
   - request_delist：pending_delist（原因仍用 review_comment，后续可结构化）；
   - begin_update：pending_update + draft_content 原子写入；
   - approve_update：应用 draft（description/tags）+ listed + 清 draft 同一事务；
   - reject/cancel_update：清 draft + listed；
   - admin_publish：保持现有事务（status+market+visibility+pre+is_current）。
3. 合并三套下架实现；`admin_unpublished` 停止写入（保留列与读兼容）；`unlisted` 明确为遗留状态（relist 允许 delisted/unlisted → listed）。
4. 纯函数/表单测覆盖允许与拒绝的迁移；真实 PG E2E 覆盖主链与并发。

## 非目标

- 不引入状态历史表/工作流引擎（建议独立 REQ）。
- 不改前端。
- 不做 delist reason 结构化列（记录为后续）。

## 验收

见 `acceptance.md`。
