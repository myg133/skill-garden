-- 团队与组织解耦（租户级平铺）
--
-- 背景：原模型 groups.organization_id NOT NULL + UNIQUE(organization_id, slug)，
-- 且所有接口都先 require_org_member(organization_id)，导致「一个项目团队包含
-- 多个部门成员」这种场景在数据模型上就不成立。
--
-- 目标：
--   * 团队属于租户（tenant_id），与组织无关
--   * organization_id 变为可选的「归属部门」标签，仅用于展示/筛选，不参与鉴权
--   * 组织被删除时不再级联删除团队（改为 SET NULL）
--   * 可见性分级：private（仅成员）/ tenant（同租户可见）
--
-- 注意：tenant_id 允许 NULL 是为了兼容 organization_id 原本就无租户的历史行，
-- 应用层写入时强制非空。

ALTER TABLE groups
    ADD COLUMN IF NOT EXISTS tenant_id uuid REFERENCES tenants(id) ON DELETE CASCADE;

-- 从原所属组织回填租户
UPDATE groups g
   SET tenant_id = o.tenant_id
  FROM organizations o
 WHERE g.organization_id = o.id
   AND g.tenant_id IS NULL;

-- 归属部门改为可选，且组织删除不再级联删除团队
ALTER TABLE groups ALTER COLUMN organization_id DROP NOT NULL;

ALTER TABLE groups DROP CONSTRAINT IF EXISTS groups_organization_id_fkey;
ALTER TABLE groups
    ADD CONSTRAINT groups_organization_id_fkey
    FOREIGN KEY (organization_id) REFERENCES organizations(id) ON DELETE SET NULL;

-- 唯一性从「组织内唯一」改为「租户内唯一」
ALTER TABLE groups DROP CONSTRAINT IF EXISTS groups_organization_id_slug_key;
ALTER TABLE groups
    DROP CONSTRAINT IF EXISTS groups_tenant_id_slug_key;
ALTER TABLE groups
    ADD CONSTRAINT groups_tenant_id_slug_key UNIQUE (tenant_id, slug);

CREATE INDEX IF NOT EXISTS idx_groups_tenant_id ON groups (tenant_id);

-- 可见性：private 仅成员可见；tenant 同租户可见
ALTER TABLE groups
    ADD COLUMN IF NOT EXISTS visibility varchar(20) NOT NULL DEFAULT 'private';
