-- Migration: 057_agent_setup_tokens
-- One-time bootstrap tokens for agent self-setup.
--
-- The token is exchanged for the API key the user just created, so the long-lived
-- key never has to travel through chat transcripts. Tokens expire by USE only
-- (no TTL): the first successful redemption wins, every later attempt fails.

CREATE TABLE IF NOT EXISTS agent_setup_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    token_hash VARCHAR(64) NOT NULL UNIQUE,
    token_prefix VARCHAR(16) NOT NULL,
    api_key_ciphertext TEXT NOT NULL,
    identity_id UUID NOT NULL REFERENCES identities(id) ON DELETE CASCADE,
    tenant_id UUID REFERENCES tenants(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    used_at TIMESTAMPTZ,
    used_ip TEXT,
    used_user_agent TEXT
);

CREATE INDEX IF NOT EXISTS idx_agent_setup_tokens_identity
    ON agent_setup_tokens(identity_id);

CREATE INDEX IF NOT EXISTS idx_agent_setup_tokens_unused
    ON agent_setup_tokens(token_hash) WHERE used_at IS NULL;
