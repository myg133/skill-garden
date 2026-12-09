//! Database migrations

use sqlx::PgPool;
use std::path::Path;

use super::error::{DbError, DbResult};

const MIGRATIONS: &[(&str, &str)] = &[
    (
        "001_initial_schema",
        include_str!("migrations/001_initial_schema.sql"),
    ),
    (
        "002_add_skill_status",
        include_str!("migrations/002_add_skill_status.sql"),
    ),
    (
        "003_seed_admin_agent",
        include_str!("migrations/003_seed_admin_agent.sql"),
    ),
    (
        "004_add_organizations",
        include_str!("migrations/004_add_organizations.sql"),
    ),
    (
        "005_add_sessions",
        include_str!("migrations/005_add_sessions.sql"),
    ),
    (
        "006_add_org_tools",
        include_str!("migrations/006_add_org_tools.sql"),
    ),
    (
        "007_add_skill_policies",
        include_str!("migrations/007_add_skill_policies.sql"),
    ),
    (
        "008_add_skill_git_and_org_fields",
        include_str!("migrations/008_add_skill_git_and_org_fields.sql"),
    ),
    (
        "009_add_agent_id_column",
        include_str!("migrations/009_add_agent_id_column.sql"),
    ),
    (
        "010_add_admin_users",
        include_str!("migrations/010_add_admin_users.sql"),
    ),
    (
        "011_add_session_skill_fields",
        include_str!("migrations/011_add_session_skill_fields.sql"),
    ),
    (
        "012_add_session_context",
        include_str!("migrations/012_add_session_context.sql"),
    ),
    (
        "013_add_tenants",
        include_str!("migrations/013_add_tenants.sql"),
    ),
    (
        "014_add_identities_and_roles",
        include_str!("migrations/014_add_identities_and_roles.sql"),
    ),
    (
        "015_add_api_keys_and_audit",
        include_str!("migrations/015_add_api_keys_and_audit.sql"),
    ),
    (
        "016_drop_skills_agent_fk",
        include_str!("migrations/016_drop_skills_agent_fk.sql"),
    ),
    (
        "017_add_user_model_and_org_memberships",
        include_str!("migrations/017_add_user_model_and_org_memberships.sql"),
    ),
    (
        "018_add_rbac_and_group_skills",
        include_str!("migrations/018_add_rbac_and_group_skills.sql"),
    ),
    (
        "019_add_system_role_assignments",
        include_str!("migrations/019_add_system_role_assignments.sql"),
    ),
    (
        "020_add_organization_slug_unique",
        include_str!("migrations/020_add_organization_slug_unique.sql"),
    ),
    (
        "021_merge_admin_users_into_identities",
        include_str!("migrations/021_merge_admin_users_into_identities.sql"),
    ),
    (
        "022_add_skill_versions",
        include_str!("migrations/022_add_skill_versions.sql"),
    ),
    (
        "023_add_git_remote_url",
        include_str!("migrations/023_add_git_remote_url.sql"),
    ),
    (
        "024_enhance_agents",
        include_str!("migrations/024_enhance_agents.sql"),
    ),
    (
        "025_fix_sessions_identity",
        include_str!("migrations/025_fix_sessions_identity.sql"),
    ),
    (
        "026_rbac_and_download_tokens",
        include_str!("migrations/026_rbac_and_download_tokens.sql"),
    ),
    (
        "027_cli_and_review_enhancements",
        include_str!("migrations/027_cli_and_review_enhancements.sql"),
    ),
    (
        "028_add_admin_unpublished",
        include_str!("migrations/028_add_admin_unpublished.sql"),
    ),
    (
        "029_add_unified_admin_auth",
        include_str!("migrations/029_add_unified_admin_auth.sql"),
    ),
    (
        "030_add_tenant_role_assignments",
        include_str!("migrations/030_add_tenant_role_assignments.sql"),
    ),
    (
        "031_seed_admin_user",
        include_str!("migrations/031_seed_admin_user.sql"),
    ),
    (
        "032_add_marketplace_status",
        include_str!("migrations/032_add_marketplace_status.sql"),
    ),
    (
        "033_add_marketplace_permissions",
        include_str!("migrations/033_add_marketplace_permissions.sql"),
    ),
    (
        "034_cleanup_legacy_permissions",
        include_str!("migrations/034_cleanup_legacy_permissions.sql"),
    ),
    (
        "035_add_pending_delist_status",
        include_str!("migrations/035_add_pending_delist_status.sql"),
    ),
    (
        "036_add_draft_content",
        include_str!("migrations/036_add_draft_content.sql"),
    ),
    (
        "037_remove_market_admin_internal_review",
        include_str!("migrations/037_remove_market_admin_internal_review.sql"),
    ),
    (
        "038_add_is_current_and_tenant_perms",
        include_str!("migrations/038_add_is_current_and_tenant_perms.sql"),
    ),
    (
        "039_drop_unused_organization_identities",
        include_str!("migrations/039_drop_unused_organization_identities.sql"),
    ),
    (
        "040_remove_market_admin_tenant_read",
        include_str!("migrations/040_remove_market_admin_tenant_read.sql"),
    ),
    (
        "041_add_org_join_requests",
        include_str!("migrations/041_add_org_join_requests.sql"),
    ),
    (
        "042_add_tenant_creation_requests",
        include_str!("migrations/042_add_tenant_creation_requests.sql"),
    ),
    (
        "043_drop_evaluations_agent_fk",
        include_str!("migrations/043_drop_evaluations_agent_fk.sql"),
    ),
    (
        "044_expand_pre_marketplace_visibility_check",
        include_str!("migrations/044_expand_pre_marketplace_visibility_check.sql"),
    ),
    (
        "045_comment_is_system_admin",
        include_str!("migrations/045_comment_is_system_admin.sql"),
    ),
    (
        "046_governance_backfill",
        include_str!("migrations/046_governance_backfill.sql"),
    ),
    (
        "047_agent_plugins",
        include_str!("migrations/047_agent_plugins.sql"),
    ),
    (
        "048_plugin_market",
        include_str!("migrations/048_plugin_market.sql"),
    ),
    (
        "049_skill_tenant",
        include_str!("migrations/049_skill_tenant.sql"),
    ),
    (
        "050_plugin_package_hash",
        include_str!("migrations/050_plugin_package_hash.sql"),
    ),
    (
        "051_add_api_key_tenant",
        include_str!("migrations/051_add_api_key_tenant.sql"),
    ),
    (
        "052_backfill_user_skill_owner",
        include_str!("migrations/052_backfill_user_skill_owner.sql"),
    ),
    (
        "053_add_default_tenant",
        include_str!("migrations/053_add_default_tenant.sql"),
    ),
    (
        "054_seed_default_tenant",
        include_str!("migrations/054_seed_default_tenant.sql"),
    ),
    (
        "055_tenant_idp_scim",
        include_str!("migrations/055_tenant_idp_scim.sql"),
    ),
    (
        "056_sso_auth_states",
        include_str!("migrations/056_sso_auth_states.sql"),
    ),
    (
        "057_agent_setup_tokens",
        include_str!("migrations/057_agent_setup_tokens.sql"),
    ),
    (
        "058_teams_tenant_scope",
        include_str!("migrations/058_teams_tenant_scope.sql"),
    ),
    (
        "059_evaluation_rating",
        include_str!("migrations/059_evaluation_rating.sql"),
    ),
];

/// Split SQL statements by semicolons, filtering out empty statements and comments.
/// This function handles dollar quotes ($$) commonly used in PostgreSQL function definitions.
fn split_sql_statements(sql: &str) -> Vec<String> {
    let mut results = Vec::new();
    let mut current = String::new();
    let mut in_dollar_quote = false;
    let mut chars = sql.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '$' {
            // Check for dollar quote start/end ($$ or more)
            let mut tag_end = 1;
            while chars.peek() == Some(&'$') {
                chars.next();
                tag_end += 1;
            }

            if tag_end >= 2 {
                current.push_str(&"$".repeat(tag_end));
                in_dollar_quote = !in_dollar_quote;
            } else {
                current.push(ch);
            }
        } else if ch == ';' && !in_dollar_quote {
            // End of statement
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                results.push(trimmed.to_string());
            }
            current = String::new();
        } else {
            current.push(ch);
        }
    }

    // Handle remaining content (no trailing semicolon)
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        results.push(trimmed.to_string());
    }

    results
}

pub async fn run_migrations(pool: &PgPool, _migrations_path: &Path) -> DbResult<()> {
    // Create migrations tracking table if not exists
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS _migrations (
            name VARCHAR(255) PRIMARY KEY,
            applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#,
    )
    .execute(pool)
    .await
    .map_err(|e| DbError::QueryError(format!("Failed to create migrations table: {}", e)))?;

    // Run each migration if not already applied
    for (name, sql) in MIGRATIONS {
        let already_applied: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM _migrations WHERE name = $1)")
                .bind(*name)
                .fetch_one(pool)
                .await
                .map_err(|e| {
                    DbError::QueryError(format!("Failed to check migration {}: {}", name, e))
                })?;

        if !already_applied {
            tracing::info!("Running migration: {}", name);

            // Split SQL by semicolons and execute each statement
            for stmt in &split_sql_statements(sql) {
                sqlx::query(stmt).execute(pool).await.map_err(|e| {
                    DbError::QueryError(format!("Failed to run statement in {}: {}", name, e))
                })?;
            }

            sqlx::query("INSERT INTO _migrations (name) VALUES ($1)")
                .bind(*name)
                .execute(pool)
                .await
                .map_err(|e| {
                    DbError::QueryError(format!("Failed to record migration {}: {}", name, e))
                })?;

            tracing::info!("Migration {} completed", name);
        }
    }

    Ok(())
}

pub async fn check_migrations(pool: &PgPool) -> DbResult<bool> {
    let row: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'agents'",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| DbError::QueryError(format!("Failed to check migrations: {}", e)))?;

    Ok(row.0 > 0)
}
