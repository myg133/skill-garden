-- Migration: 051_add_api_key_tenant
-- Bind API keys to an explicit tenant so tenant-scoped admin views are unambiguous.

ALTER TABLE api_keys
    ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES tenants(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_api_keys_tenant_id ON api_keys(tenant_id);

-- Prefer the tenant of the key's organization when present.
UPDATE api_keys ak
SET tenant_id = o.tenant_id
FROM organizations o
WHERE ak.organization_id = o.id
  AND ak.tenant_id IS NULL;

-- Backfill identities that belong to exactly one tenant. Ambiguous identities stay NULL.
WITH identity_tenants AS (
    SELECT identity_id, (array_agg(tenant_id))[1] AS tenant_id
    FROM (
        SELECT om.identity_id, o.tenant_id
        FROM org_memberships om
        JOIN organizations o ON o.id = om.organization_id
        UNION
        SELECT tra.identity_id, tra.tenant_id
        FROM tenant_role_assignments tra
    ) memberships
    GROUP BY identity_id
    HAVING COUNT(DISTINCT tenant_id) = 1
)
UPDATE api_keys ak
SET tenant_id = it.tenant_id
FROM identity_tenants it
WHERE ak.identity_id = it.identity_id
  AND ak.tenant_id IS NULL;
