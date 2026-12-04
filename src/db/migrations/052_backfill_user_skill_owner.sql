-- Migration: 052_backfill_user_skill_owner
-- User-owned skills uploaded before the owner_id fix have owner_id NULL.

UPDATE skills
SET owner_id = author_identity_id
WHERE owner_type = 'user'
  AND owner_id IS NULL
  AND author_identity_id IS NOT NULL;
