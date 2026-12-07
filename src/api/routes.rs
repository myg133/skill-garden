//! API Routes Configuration

use axum::{
    routing::{delete, get, patch, post, put},
    Router,
};

use super::handlers::*;

pub fn create_api_router(state: ApiState) -> Router<ApiState> {
    Router::new()
        // Agent bootstrap: static setup guide + one-time token exchange
        .route("/agent/setup.md", get(setup_md_handler))
        .route("/api/v1/agent/bootstrap", post(bootstrap_handler))
        // v1 API routes
        .route("/api/v1/skills", get(list_skills_handler))
        .route("/api/v1/skills", post(create_skill_handler))
        .route("/api/v1/skills/upload", post(upload_skill_handler))
        .route(
            "/api/v1/skills/upload/preview",
            post(upload_skill_preview_handler),
        )
        .route(
            "/api/v1/skills/upload/preview/:preview_id/files/*path",
            get(get_preview_file_handler),
        )
        .route(
            "/api/v1/skills/upload/preview/:preview_id/confirm",
            post(confirm_skill_upload_handler),
        )
        .route(
            "/api/v1/skills/:id/plugin-package",
            get(export_skill_plugin_handler),
        )
        .route("/api/v1/plugins/import", post(import_agent_plugin_handler))
        .route("/api/v1/plugins", get(list_plugins_handler))
        .route("/api/v1/plugins/:id", get(get_plugin_handler))
        .route("/api/v1/plugins/:id/submit", post(submit_plugin_handler))
        .route("/api/v1/plugins/:id/delist", post(delist_plugin_handler))
        .route("/api/v1/plugins/:id/install", get(install_plugin_handler))
        .route(
            "/api/v1/admin/plugins/:id/review",
            post(review_plugin_handler),
        )
        .route(
            "/api/v1/admin/plugins/:id/mcp/probe",
            post(probe_plugin_mcp_handler),
        )
        .route("/api/v1/skills/:id", get(get_skill_handler))
        .route("/api/v1/skills/:id", put(update_skill_handler))
        .route("/api/v1/skills/:id", delete(delete_skill_handler))
        .route("/api/v1/skills/:id/stats", get(get_skill_stats_handler))
        .route("/api/v1/skills/:id/files", get(list_skill_files_handler))
        .route(
            "/api/v1/skills/:id/files/*path",
            get(get_skill_file_handler),
        )
        .route(
            "/api/v1/skills/:id/submit-review",
            post(submit_review_skill_handler),
        )
        .route("/api/v1/skills/:id/approve", post(approve_skill_handler))
        .route("/api/v1/skills/:id/reject", post(reject_skill_handler))
        .route("/api/v1/skills/:id/publish", post(publish_skill_handler))
        .route(
            "/api/v1/skills/:id/submit-to-marketplace",
            post(submit_to_marketplace_handler),
        )
        .route("/api/v1/skills/:id/groups", get(list_skill_groups_handler))
        .route(
            "/api/v1/skills/:id/groups",
            post(add_skill_to_group_handler),
        )
        .route(
            "/api/v1/skills/:id/groups/:group_id",
            delete(remove_skill_from_group_handler),
        )
        // Skill tarball download (token-protected, generated from data/skills/)
        .route(
            "/api/v1/skills/:name/download/:version",
            get(download_skill_handler),
        )
        // CLI binary download (token-protected, generated from cli-dist/)
        .route(
            "/api/v1/cli/download/:version/:target",
            get(download_cli_handler),
        )
        // Skill version management
        .route(
            "/api/v1/skills/:name/versions",
            get(list_skill_versions_handler),
        )
        .route(
            "/api/v1/skills/:name/versions/diff",
            get(get_skill_version_diff_handler),
        )
        .route(
            "/api/v1/skills/:name/tags",
            get(list_skill_git_tags_handler),
        )
        // Version rollback (author / org member)
        .route(
            "/api/v1/skills/:name/rollback",
            post(rollback_skill_handler),
        )
        // GitLab remote sync
        .route(
            "/api/v1/skills/:name/sync",
            post(sync_skill_from_gitlab_handler),
        )
        .route(
            "/api/v1/skills/:name/clone",
            post(clone_skill_from_gitlab_handler),
        )
        .route(
            "/api/v1/skills/:name/remote",
            get(get_skill_remote_info_handler),
        )
        .route("/api/v1/marketplace", get(marketplace_handler))
        .route("/api/v1/evaluations", post(create_evaluation_handler))
        .route("/api/v1/auth/agent/register", post(register_agent_handler))
        .route("/api/v1/auth/agent/token", post(get_token_handler))
        // Tenant SSO entry points
        .route("/api/v1/auth/sso/providers", get(list_providers))
        .route("/api/v1/auth/sso/:provider/start", get(oidc_start))
        .route("/api/v1/auth/sso/:provider/callback", get(oidc_callback))
        .route(
            "/api/v1/auth/sso/saml/:tenant_slug/metadata",
            get(saml_metadata),
        )
        .route("/api/v1/auth/sso/saml/:tenant_slug/start", get(saml_start))
        .route("/api/v1/auth/sso/saml/:tenant_slug/acs", post(saml_acs))
        .route("/api/v1/auth/login", post(user_login_handler))
        .route("/api/v1/auth/register", post(user_register_handler))
        .route(
            "/api/v1/auth/forgot-password",
            post(forgot_password_handler),
        )
        .route("/api/v1/auth/reset-password", post(reset_password_handler))
        // User routes
        .route("/api/v1/users/me", delete(delete_user_me_handler))
        .route("/api/v1/users/me", get(get_user_me_handler))
        .route("/api/v1/users/me", put(update_user_me_handler))
        .route("/api/v1/users/me/orgs", get(get_user_orgs_handler))
        .route(
            "/api/v1/users/me/permissions",
            get(get_my_permissions_handler),
        )
        // My skills (user-facing)
        .route("/api/v1/my-skills", get(list_my_skills_handler))
        .route(
            "/api/v1/users/me/audit-logs",
            get(list_my_audit_logs_handler),
        )
        .route("/api/v1/users/:username", get(get_user_by_username_handler))
        // API Key routes (user-facing self-service)
        .route("/api/v1/api-keys", get(list_my_api_keys_handler))
        .route("/api/v1/api-keys", post(create_my_api_key_handler))
        .route("/api/v1/api-keys/:id", delete(revoke_my_api_key_handler))
        .route(
            "/api/v1/api-keys/:id",
            patch(update_my_api_key_status_handler),
        )
        // Agent routes (user-facing self-service)
        .route("/api/v1/agents", get(list_my_agents_handler))
        .route("/api/v1/agents/:agent_id", delete(revoke_my_agent_handler))
        // Org slug-based Group management (6.6)
        .route("/api/v1/orgs/:slug/groups", get(list_org_groups_handler))
        .route("/api/v1/orgs/:slug/groups", post(create_org_group_handler))
        .route(
            "/api/v1/orgs/:slug/groups/:group_id",
            get(get_org_group_handler),
        )
        .route(
            "/api/v1/orgs/:slug/groups/:group_id",
            put(update_org_group_handler),
        )
        .route(
            "/api/v1/orgs/:slug/groups/:group_id",
            delete(delete_org_group_handler),
        )
        // Org slug-based Group member management (6.6)
        .route(
            "/api/v1/orgs/:slug/groups/:group_id/members",
            get(list_org_group_members_handler),
        )
        .route(
            "/api/v1/orgs/:slug/groups/:group_id/members/:username",
            put(update_org_group_member_handler),
        )
        .route(
            "/api/v1/orgs/:slug/groups/:group_id/members/:username",
            delete(remove_org_group_member_handler),
        )
        // Org slug-based Group-Skill association (6.6)
        .route(
            "/api/v1/orgs/:slug/groups/:group_id/skills",
            get(list_org_group_skills_handler),
        )
        .route(
            "/api/v1/orgs/:slug/groups/:group_id/skills",
            post(add_org_group_skill_handler),
        )
        .route(
            "/api/v1/orgs/:slug/groups/:group_id/skills/:skill_id",
            delete(remove_org_group_skill_handler),
        )
        // Admin routes (under /api/v1/admin)
        .route("/api/v1/admin/stats", get(get_admin_stats_handler))
        .route(
            "/api/v1/admin/skills/:id/unpublish",
            post(admin_unpublish_skill_handler),
        )
        .route(
            "/api/v1/admin/skills/:id/publish",
            post(admin_publish_skill_handler),
        )
        // Marketplace review routes
        .route(
            "/api/v1/admin/marketplace/:id/approve",
            post(marketplace_review_approve_handler),
        )
        .route(
            "/api/v1/admin/marketplace/:id/reject",
            post(marketplace_review_reject_handler),
        )
        .route(
            "/api/v1/admin/marketplace/:id/relist",
            post(marketplace_relist_handler),
        )
        .route(
            "/api/v1/admin/marketplace/:id/delist",
            post(marketplace_delist_handler),
        )
        // Marketplace delist request/approve/reject
        .route(
            "/api/v1/skills/:id/request-delist",
            post(request_marketplace_delist_handler),
        )
        .route(
            "/api/v1/admin/marketplace/:id/approve-delist",
            post(marketplace_approve_delist_handler),
        )
        .route(
            "/api/v1/admin/marketplace/:id/reject-delist",
            post(marketplace_reject_delist_handler),
        )
        // Marketplace update review routes
        .route(
            "/api/v1/admin/marketplace/:id/approve-update",
            post(marketplace_approve_update_handler),
        )
        .route(
            "/api/v1/admin/marketplace/:id/reject-update",
            post(marketplace_reject_update_handler),
        )
        .route(
            "/api/v1/skills/:id/cancel-update",
            post(cancel_update_handler),
        )
        // Marketplace stats
        .route(
            "/api/v1/admin/marketplace/stats",
            get(marketplace_stats_handler),
        )
        // Skill state transition history
        .route(
            "/api/v1/admin/skills/:id/transitions",
            get(list_skill_transitions_handler),
        )
        .route("/api/v1/admin/audit-logs", get(list_audit_logs_handler))
        .route("/api/v1/admin/status", get(get_admin_status_handler))
        // v0.4 multi-tenant routes
        .route("/api/v1/organizations", post(create_org_handler))
        .route("/api/v1/organizations", get(list_orgs_handler))
        .route("/api/v1/organizations/:id", get(get_org_handler))
        .route("/api/v1/organizations/:id", put(update_org_handler))
        .route("/api/v1/organizations/:id", delete(delete_org_handler))
        // Org slug-based routes (6.3)
        .route("/api/v1/orgs/:slug", get(get_org_by_slug_handler))
        .route("/api/v1/orgs/:slug/skills", get(list_org_skills_handler))
        .route("/api/v1/orgs/:slug/skills", post(create_org_skill_handler))
        .route("/api/v1/orgs/:slug/reviews", get(list_org_reviews_handler))
        .route(
            "/api/v1/orgs/:slug/members",
            get(list_org_members_by_slug_handler),
        )
        .route(
            "/api/v1/orgs/:slug/members",
            post(invite_org_member_handler),
        )
        .route(
            "/api/v1/orgs/id/:org_id/members",
            get(list_org_members_by_id_handler),
        )
        .route(
            "/api/v1/orgs/id/:org_id/members/invite",
            post(invite_org_member_by_id_handler),
        )
        .route(
            "/api/v1/orgs/id/:org_id/members/:username",
            put(update_org_member_by_id_handler),
        )
        .route(
            "/api/v1/orgs/id/:org_id/members/:username",
            delete(remove_org_member_by_id_handler),
        )
        .route(
            "/api/v1/orgs/:slug/members/:username",
            put(update_org_member_handler),
        )
        .route(
            "/api/v1/orgs/:slug/members/:username",
            delete(remove_org_member_by_slug_handler),
        )
        // Organization Join Request routes (by org UUID)
        .route(
            "/api/v1/orgs/:id/join-request",
            post(create_join_request_handler),
        )
        .route(
            "/api/v1/orgs/:id/join-request",
            delete(cancel_join_request_handler),
        )
        .route(
            "/api/v1/orgs/:id/my-join-request",
            get(get_my_join_request_handler),
        )
        .route(
            "/api/v1/orgs/:id/join-requests",
            get(list_join_requests_handler),
        )
        .route(
            "/api/v1/orgs/:id/join-requests/:request_id",
            put(review_join_request_handler),
        )
        // Group member management (6.6)
        .route(
            "/api/v1/groups/:id/members",
            get(list_group_members_handler),
        )
        .route("/api/v1/groups/:id/members", post(add_group_member_handler))
        .route(
            "/api/v1/groups/:id/members/:agent_id",
            put(update_group_member_handler),
        )
        .route(
            "/api/v1/groups/:id/members/:agent_id",
            delete(remove_group_member_handler),
        )
        // Group permission management
        .route(
            "/api/v1/groups/default-permissions",
            get(list_group_default_permissions_handler),
        )
        .route(
            "/api/v1/groups/:id/permissions",
            get(list_group_permissions_handler),
        )
        .route(
            "/api/v1/groups/:id/permissions",
            put(update_group_permission_handler),
        )
        .route(
            "/api/v1/groups/:id/permissions/:permission_code",
            delete(delete_group_permission_handler),
        )
        // Organization member routes
        .route(
            "/api/v1/admin/orgs/:org_id/members",
            get(list_org_members_handler),
        )
        .route(
            "/api/v1/admin/orgs/:org_id/members",
            post(add_org_member_handler),
        )
        .route(
            "/api/v1/admin/orgs/:org_id/members/:agent_id",
            delete(remove_org_member_handler),
        )
        .route(
            "/api/v1/admin/orgs/:org_id/stats",
            get(get_org_stats_handler),
        )
        // Session routes (read-only admin view; sessions auto-created by MCP)
        .route("/api/v1/sessions", get(list_sessions_handler))
        .route("/api/v1/sessions/:id", get(get_session_handler))
        .route("/api/v1/sessions/:id/end", post(end_session_handler))
        .route(
            "/api/v1/sessions/:id/declare",
            post(session_declare_handler),
        )
        .route("/api/v1/org-tools", post(register_org_tool_handler))
        .route("/api/v1/org-tools", get(list_all_org_tools_handler))
        .route(
            "/api/v1/org-tools/:id/approve",
            post(approve_org_tool_handler),
        )
        .route(
            "/api/v1/org-tools/:id/reject",
            post(reject_org_tool_handler),
        )
        .route("/api/v1/org-tools/:id", delete(delete_org_tool_handler))
        .route("/api/v1/org-tools/:id", get(list_org_tools_handler))
        // Sandbox routes — admin
        .route("/api/v1/admin/sandboxes", get(list_sandboxes_handler))
        .route(
            "/api/v1/admin/sandboxes/health",
            get(get_sandbox_health_handler),
        )
        .route(
            "/api/v1/admin/sandboxes/:key",
            delete(remove_sandbox_handler),
        )
        // Sandbox routes — user-facing
        .route("/api/v1/sandboxes", get(list_sandbox_status_handler))
        .route("/api/v1/sandboxes/release", post(release_sandbox_handler))
        // Tool execution
        .route("/api/v1/tools/execute", post(execute_tool_handler))
        .route(
            "/api/v1/tools/execute-platform",
            post(execute_platform_tool_handler),
        )
        // Git Proxy routes
        .route(
            "/api/v1/admin/git/:repo_id/branches",
            get(list_git_branches_handler),
        )
        .route(
            "/api/v1/admin/git/:repo_id/commits/:limit",
            get(get_git_commits_handler),
        )
        .route(
            "/api/v1/admin/git/:repo_id/file/*path",
            get(get_git_file_handler),
        )
        .route(
            "/api/v1/admin/git/:repo_id/diff/:from/:to",
            get(get_git_diff_handler),
        )
        .route("/api/v1/admin/git/validate", post(validate_git_url_handler))
        .route(
            "/api/v1/admin/git/health",
            get(get_git_proxy_health_handler),
        )
        // Tenant routes
        .route("/api/v1/admin/tenants", get(list_tenants_handler))
        .route("/api/v1/admin/tenants", post(create_tenant_handler))
        .route("/api/v1/admin/tenants/:id", get(get_tenant_handler))
        .route("/api/v1/admin/tenants/:id", put(update_tenant_handler))
        .route("/api/v1/admin/tenants/:id", delete(delete_tenant_handler))
        .route(
            "/api/v1/admin/tenants/:id/default",
            post(set_default_tenant_handler),
        )
        // SCIM 2.0 (Bearer token scoped to a tenant)
        .route(
            "/scim/v2/:tenant_slug/ServiceProviderConfig",
            get(service_provider_config),
        )
        .route("/scim/v2/:tenant_slug/ResourceTypes", get(resource_types))
        .route("/scim/v2/:tenant_slug/Users", get(list_users))
        .route("/scim/v2/:tenant_slug/Users", post(create_user))
        .route("/scim/v2/:tenant_slug/Users/:id", get(get_user))
        .route("/scim/v2/:tenant_slug/Users/:id", put(replace_user))
        .route("/scim/v2/:tenant_slug/Users/:id", patch(patch_user))
        .route("/scim/v2/:tenant_slug/Users/:id", delete(delete_user))
        .route("/scim/v2/:tenant_slug/Groups", get(list_groups))
        .route("/scim/v2/:tenant_slug/Groups", post(create_group))
        .route("/scim/v2/:tenant_slug/Groups/:id", get(get_group))
        .route("/scim/v2/:tenant_slug/Groups/:id", put(replace_group))
        .route("/scim/v2/:tenant_slug/Groups/:id", patch(patch_group))
        .route("/scim/v2/:tenant_slug/Groups/:id", delete(delete_group))
        // Tenant-scoped SSO / SCIM configuration
        .route("/api/v1/tenants/:id/members", get(list_tenant_members_handler))
        .route("/api/v1/tenants/:id/idp", get(list_idp_configs_handler))
        .route(
            "/api/v1/tenants/:id/idp/:provider",
            put(save_idp_config_handler),
        )
        .route(
            "/api/v1/tenants/:id/idp/:provider",
            delete(delete_idp_config_handler),
        )
        .route("/api/v1/tenants/:id/scim", get(get_scim_config_handler))
        .route("/api/v1/tenants/:id/scim", put(update_scim_config_handler))
        .route(
            "/api/v1/tenants/:id/scim/token",
            post(rotate_scim_token_handler),
        )
        // Tenant creation request routes (self-service approval workflow)
        .route(
            "/api/v1/admin/tenants/requests",
            post(create_tenant_request_handler),
        )
        .route(
            "/api/v1/admin/tenants/requests",
            get(list_tenant_requests_handler),
        )
        .route(
            "/api/v1/admin/tenants/requests/:id",
            get(get_tenant_request_handler),
        )
        .route(
            "/api/v1/admin/tenants/requests/:id",
            put(review_tenant_request_handler),
        )
        // Identity routes
        .route("/api/v1/admin/identities", get(list_identities_handler))
        .route("/api/v1/admin/identities", post(create_identity_handler))
        .route("/api/v1/admin/identities/:id", get(get_identity_handler))
        .route("/api/v1/admin/identities/:id", put(update_identity_handler))
        .route(
            "/api/v1/admin/identities/:id",
            delete(delete_identity_handler),
        )
        // Identity search (authenticated users)
        .route("/api/v1/identities/search", get(search_identities_handler))
        // Group routes
        .route("/api/v1/admin/groups", get(list_groups_handler))
        .route("/api/v1/admin/groups", post(create_group_handler))
        .route("/api/v1/admin/groups/:id", get(get_group_handler))
        .route("/api/v1/admin/groups/:id", put(update_group_handler))
        .route("/api/v1/admin/groups/:id", delete(delete_group_handler))
        // Role routes
        .route("/api/v1/admin/roles", get(list_roles_handler))
        .route("/api/v1/admin/roles", post(create_role_handler))
        .route("/api/v1/admin/roles/:id", get(get_role_handler))
        .route("/api/v1/admin/roles/:id", put(update_role_handler))
        .route("/api/v1/admin/roles/:id", delete(delete_role_handler))
        // Identity role assignment routes
        .route(
            "/api/v1/admin/identities/:id/roles",
            get(get_identity_roles_handler),
        )
        .route(
            "/api/v1/admin/identities/:id/roles",
            post(grant_identity_role_handler),
        )
        .route(
            "/api/v1/admin/identities/:id/roles/:role_id",
            delete(revoke_identity_role_handler),
        )
        .route(
            "/api/v1/admin/identities/:id/permissions",
            get(get_identity_permissions_handler),
        )
        .route(
            "/api/v1/admin/identities/:id/system-roles",
            get(get_identity_system_roles_handler),
        )
        .route(
            "/api/v1/admin/identities/:id/permission-context",
            get(get_permission_context_handler),
        )
        // System role assignment routes
        .route(
            "/api/v1/admin/system-role-assignments",
            get(list_system_role_assignments_handler),
        )
        .route(
            "/api/v1/admin/system-role-assignments",
            post(assign_system_role_handler),
        )
        .route(
            "/api/v1/admin/system-role-assignments",
            delete(revoke_system_role_handler),
        )
        // Marketplace reviewer assignment routes (marketplace_admin manages reviewers)
        .route(
            "/api/v1/admin/marketplace-reviewers",
            get(list_marketplace_reviewers_handler),
        )
        .route(
            "/api/v1/admin/marketplace-reviewers",
            post(assign_marketplace_reviewer_handler),
        )
        .route(
            "/api/v1/admin/marketplace-reviewers",
            delete(revoke_marketplace_reviewer_handler),
        )
        // Tenant role assignment routes (super_admin / tenant_admin manages org admins)
        .route(
            "/api/v1/admin/tenant-role-assignments",
            get(list_tenant_role_assignments_handler),
        )
        .route(
            "/api/v1/admin/tenant-role-assignments",
            post(assign_tenant_role_handler),
        )
        .route(
            "/api/v1/admin/tenant-role-assignments",
            delete(revoke_tenant_role_handler),
        )
        // Role permission routes
        .route(
            "/api/v1/admin/role-permissions",
            get(list_role_permissions_handler),
        )
        .route(
            "/api/v1/admin/role-permissions",
            post(create_role_permission_handler),
        )
        .route(
            "/api/v1/admin/role-permissions",
            delete(delete_role_permission_handler),
        )
        // Permission check
        .route(
            "/api/v1/admin/permissions/check",
            post(check_permission_handler),
        )
        // API Key routes
        .route("/api/v1/admin/api-keys", get(list_api_keys_handler))
        .route("/api/v1/admin/api-keys", post(create_api_key_handler))
        .route("/api/v1/admin/api-keys/:id", delete(delete_api_key_handler))
        .route(
            "/api/v1/admin/api-keys/:id",
            patch(update_api_key_status_handler),
        )
        // Audit Log Entries
        .route(
            "/api/v1/admin/audit-entries",
            get(list_audit_entries_handler),
        )
        // Admin User Management routes
        .route("/api/v1/admin/users", get(list_users_handler_admin))
        .route(
            "/api/v1/admin/users/:user_id/disable",
            put(disable_user_handler_admin),
        )
        .route(
            "/api/v1/admin/users/:user_id",
            delete(delete_user_handler_admin),
        )
        // Evaluation query/delete routes
        .route("/api/v1/evaluations", get(list_evaluations_handler))
        .route("/api/v1/evaluations/:eval_id", get(get_evaluation_handler))
        .route(
            "/api/v1/evaluations/:eval_id",
            delete(delete_evaluation_handler),
        )
        // Webhook management routes
        .route("/api/v1/admin/webhooks", get(list_webhooks_handler))
        .route("/api/v1/admin/webhooks", post(add_webhook_handler))
        .route(
            "/api/v1/admin/webhooks/:index",
            delete(remove_webhook_handler),
        )
        // GitLab remote sync (admin)
        .route(
            "/api/v1/admin/skills/gitlab-sync",
            get(sync_all_skills_from_gitlab_handler),
        )
        // GitLab webhook receiver (external)
        .route("/api/v1/webhooks/gitlab", post(gitlab_webhook_handler))
        .with_state(state)
}
