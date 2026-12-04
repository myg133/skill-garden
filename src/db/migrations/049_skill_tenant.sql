-- Every skill belongs to exactly one tenant and has a creator identity.
ALTER TABLE skills ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES tenants(id);

UPDATE skills s
SET tenant_id = o.tenant_id
FROM organizations o
WHERE s.tenant_id IS NULL
  AND s.owner_type = 'organization'
  AND s.owner_id = o.id
  AND o.tenant_id IS NOT NULL;

UPDATE skills s
SET tenant_id = (
  SELECT tr.tenant_id FROM tenant_role_assignments tr
  WHERE tr.identity_id = s.author_identity_id
  ORDER BY tr.assigned_at ASC LIMIT 1
)
WHERE s.tenant_id IS NULL AND s.author_identity_id IS NOT NULL;

UPDATE skills s
SET tenant_id = (
  SELECT o.tenant_id FROM org_memberships om
  JOIN organizations o ON o.id = om.organization_id
  WHERE om.identity_id = s.author_identity_id AND o.tenant_id IS NOT NULL
  ORDER BY om.joined_at ASC LIMIT 1
)
WHERE s.tenant_id IS NULL AND s.author_identity_id IS NOT NULL;

UPDATE skills
SET tenant_id = (SELECT id FROM tenants ORDER BY created_at ASC LIMIT 1)
WHERE tenant_id IS NULL;

UPDATE skills
SET author_identity_id = owner_id
WHERE author_identity_id IS NULL AND owner_type = 'user' AND owner_id IS NOT NULL;

UPDATE skills
SET author_identity_id = (
  SELECT identity_id FROM system_role_assignments
  WHERE role_name = 'super_admin' ORDER BY assigned_at ASC LIMIT 1
)
WHERE author_identity_id IS NULL;

ALTER TABLE skills ALTER COLUMN tenant_id SET NOT NULL;
ALTER TABLE skills ALTER COLUMN author_identity_id SET NOT NULL;

CREATE INDEX IF NOT EXISTS idx_skills_tenant ON skills(tenant_id);
