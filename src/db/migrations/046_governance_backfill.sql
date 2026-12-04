-- Migration: 046_governance_backfill
-- Description: 治理补齐（REQ-023）
--   * evaluations 记录评价归属的 tenant/organization
--   * skills 增加独立的下架原因列
--   * 新增 skill_state_transitions 记录状态迁移历史
-- 所有语句均为幂等写法，可重复执行。

-- 1. 评价归属
ALTER TABLE evaluations ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES tenants(id) ON DELETE SET NULL;
ALTER TABLE evaluations ADD COLUMN IF NOT EXISTS organization_id UUID REFERENCES organizations(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_evaluations_tenant_id ON evaluations(tenant_id);
CREATE INDEX IF NOT EXISTS idx_evaluations_organization_id ON evaluations(organization_id);

-- 回填历史评价：组织 Skill 的评价从 owner 推导 tenant/organization，个人 Skill 保持 NULL。
UPDATE evaluations e
SET organization_id = s.owner_id,
    tenant_id = o.tenant_id
FROM skills s
LEFT JOIN organizations o ON o.id = s.owner_id
WHERE e.skill_id = s.id
  AND s.owner_type = 'organization'
  AND e.organization_id IS NULL;

-- 2. 下架原因独立列（不再复用 review_comment）
ALTER TABLE skills ADD COLUMN IF NOT EXISTS marketplace_delist_reason TEXT;

COMMENT ON COLUMN skills.marketplace_delist_reason IS '作者申请下架的原因；relist 时清空。review_comment 仅用于审核意见。';

-- 3. 状态迁移历史
CREATE TABLE IF NOT EXISTS skill_state_transitions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    skill_id VARCHAR(255) NOT NULL,
    from_status VARCHAR(50),
    to_status VARCHAR(50),
    market_from VARCHAR(50),
    market_to VARCHAR(50),
    action VARCHAR(100) NOT NULL,
    actor_id UUID,
    reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_skill_state_transitions_skill
    ON skill_state_transitions(skill_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_skill_state_transitions_created
    ON skill_state_transitions(created_at DESC);
