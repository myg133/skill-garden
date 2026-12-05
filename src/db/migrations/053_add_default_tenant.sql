-- Migration: 053_add_default_tenant
-- Exactly one tenant can be the default target for new users.

ALTER TABLE tenants ADD COLUMN IF NOT EXISTS is_default BOOLEAN NOT NULL DEFAULT FALSE;

CREATE UNIQUE INDEX IF NOT EXISTS idx_tenants_single_default
    ON tenants (is_default) WHERE is_default;
