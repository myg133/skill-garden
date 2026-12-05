-- Migration: 056_sso_auth_states
-- Short-lived, single-use SSO correlation state (OIDC/OAuth2 PKCE and SAML request IDs).

CREATE TABLE IF NOT EXISTS sso_auth_states (
    state TEXT PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    provider VARCHAR(16) NOT NULL,
    code_verifier TEXT,
    nonce TEXT,
    redirect_to TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_sso_auth_states_expires
    ON sso_auth_states(expires_at);
