-- Migration: 044_expand_pre_marketplace_visibility_check
-- The original pre_marketplace_visibility CHECK from 032 only allowed
-- private/org_visible/marketplace/shared. Skills whose visibility is
-- group_visible or tenant_visible could not be listed, because saving the
-- pre-listing visibility violated the constraint.
-- Rebuild the constraint with the full set of visibility values.

ALTER TABLE skills DROP CONSTRAINT IF EXISTS chk_pre_marketplace_visibility;

ALTER TABLE skills ADD CONSTRAINT chk_pre_marketplace_visibility CHECK (
    pre_marketplace_visibility IS NULL
    OR pre_marketplace_visibility IN (
        'private',
        'group_visible',
        'org_visible',
        'tenant_visible',
        'marketplace',
        'shared'
    )
);
