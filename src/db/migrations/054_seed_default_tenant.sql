-- Migration: 054_seed_default_tenant
-- Ensure every installation has a default tenant and bind existing unbound users.

INSERT INTO tenants (name, slug, billing_plan, settings, is_default)
SELECT 'Default', 'default', 'free', '{}'::jsonb, TRUE
WHERE NOT EXISTS (SELECT 1 FROM tenants);

UPDATE tenants
SET is_default = TRUE, updated_at = NOW()
WHERE id = (
    SELECT id FROM tenants
    WHERE status = 'active' AND is_default = FALSE
    ORDER BY created_at ASC
    LIMIT 1
)
AND NOT EXISTS (SELECT 1 FROM tenants WHERE is_default = TRUE);

INSERT INTO tenant_role_assignments (identity_id, tenant_id, role_name, assigned_by)
SELECT i.id, t.id, 'member', NULL
FROM identities i
CROSS JOIN (
    SELECT id FROM tenants WHERE is_default = TRUE LIMIT 1
) t
WHERE NOT EXISTS (
    SELECT 1 FROM tenant_role_assignments tra WHERE tra.identity_id = i.id
)
ON CONFLICT (identity_id, tenant_id, role_name) DO NOTHING;
