-- Agent Plugins 1.0 compatibility metadata. Plugin packages are stored as
-- inert metadata. mcp.json is never executed by the server.

CREATE TABLE IF NOT EXISTS agent_plugins (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(64) NOT NULL,
    version VARCHAR(64),
    manifest JSONB NOT NULL,
    mcp_config JSONB,
    owner_type VARCHAR(20) NOT NULL,
    owner_id UUID NOT NULL,
    created_by UUID REFERENCES identities(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (owner_id, name, version)
);

CREATE TABLE IF NOT EXISTS agent_plugin_skills (
    plugin_id UUID NOT NULL REFERENCES agent_plugins(id) ON DELETE CASCADE,
    skill_id VARCHAR(255) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (plugin_id, skill_id)
);

CREATE INDEX IF NOT EXISTS idx_agent_plugins_owner ON agent_plugins(owner_id);
CREATE INDEX IF NOT EXISTS idx_agent_plugins_name ON agent_plugins(name);
