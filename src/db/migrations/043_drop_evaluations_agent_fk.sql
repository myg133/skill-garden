-- 043: Drop evaluations.agent_id foreign key
-- User identities (identity UUIDs) are recorded as evaluation authors and are not
-- guaranteed to exist in agents(agent_id). Keep the column and its index, only
-- remove the FK constraint so user-submitted evaluations can be persisted.

ALTER TABLE evaluations DROP CONSTRAINT IF EXISTS evaluations_agent_id_fkey;
