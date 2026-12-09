-- 评价打分（1–5 星）
--
-- 背景：evaluations 目前只记录 success / duration_ms / error_type / tags，
-- 没有可排序的「评分」。市场需要按评分排序，因此增加 rating 字段：
--   * 由使用过该 Skill 的 agent 打分（1–5）
--   * 允许为空（兼容只上报成功/失败的历史数据）
-- 聚合值（平均分、评价数）在查询时计算，不额外落冗余列。

ALTER TABLE evaluations
    ADD COLUMN IF NOT EXISTS rating smallint;

ALTER TABLE evaluations
    DROP CONSTRAINT IF EXISTS evaluations_rating_range;
ALTER TABLE evaluations
    ADD CONSTRAINT evaluations_rating_range
    CHECK (rating IS NULL OR (rating >= 1 AND rating <= 5));

CREATE INDEX IF NOT EXISTS idx_evaluations_rating ON evaluations (skill_id, rating);
