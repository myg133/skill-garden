-- Migration: 055_tenant_idp_scim
-- Tenant-scoped identity provider SSO and SCIM provisioning configuration.

CREATE TABLE IF NOT EXISTS tenant_idp_configs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    provider VARCHAR(16) NOT NULL CHECK (provider IN ('oidc', 'oauth2', 'saml')),
    enabled BOOLEAN NOT NULL DEFAULT FALSE,
    config JSONB NOT NULL DEFAULT '{}'::jsonb,
    secret_encrypted TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, provider)
);

CREATE INDEX IF NOT EXISTS idx_tenant_idp_configs_tenant
    ON tenant_idp_configs(tenant_id);

CREATE TABLE IF NOT EXISTS tenant_scim_configs (
    tenant_id UUID PRIMARY KEY REFERENCES tenants(id) ON DELETE CASCADE,
    enabled BOOLEAN NOT NULL DEFAULT FALSE,
    token_hash VARCHAR(64),
    token_prefix VARCHAR(16),
    last_used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_tenant_scim_configs_token
    ON tenant_scim_configs(token_hash);

CREATE TABLE IF NOT EXISTS tenant_external_mappings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    provider VARCHAR(16) NOT NULL DEFAULT 'scim',
    resource_type VARCHAR(16) NOT NULL CHECK (resource_type IN ('user', 'group')),
    external_id TEXT NOT NULL,
    local_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, provider, resource_type, external_id)
);

CREATE INDEX IF NOT EXISTS idx_tenant_external_mappings_local
    ON tenant_external_mappings(tenant_id, provider, resource_type, local_id);
