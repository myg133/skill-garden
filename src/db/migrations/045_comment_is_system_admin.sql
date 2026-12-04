-- Migration: 045_comment_is_system_admin
-- Description: Mark identities.is_system_admin as DEPRECATED.
--              Authorization is determined exclusively by system_role_assignments
--              (super_admin / marketplace_admin) plus tenant/org role assignments.
--              The column is retained for backward compatibility and is no longer
--              written by identity create/update APIs; a later migration may drop it.

COMMENT ON COLUMN identities.is_system_admin IS 'DEPRECATED: legacy display-only flag. Never use for authorization; system admins are identified only by system_role_assignments.';
