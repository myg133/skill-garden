-- Plugin-level marketplace metadata and stored package bytes for sandboxed MCP probes.

ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS description TEXT;
ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS status VARCHAR(32) NOT NULL DEFAULT 'pending_review';
ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS marketplace_status VARCHAR(32);
ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS visibility VARCHAR(32) NOT NULL DEFAULT 'private';
ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS install_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS review_comment TEXT;
ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS published_at TIMESTAMPTZ;
ALTER TABLE agent_plugins ADD COLUMN IF NOT EXISTS package_zip BYTEA;

CREATE INDEX IF NOT EXISTS idx_agent_plugins_status ON agent_plugins(status);
