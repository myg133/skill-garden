//! Tenant identity-provider and SCIM configuration repositories.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TenantIdpConfig {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub provider: String,
    pub enabled: bool,
    pub config: serde_json::Value,
    pub secret_encrypted: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TenantScimConfig {
    pub tenant_id: Uuid,
    pub enabled: bool,
    pub token_hash: Option<String>,
    pub token_prefix: Option<String>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TenantExternalMapping {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub provider: String,
    pub resource_type: String,
    pub external_id: String,
    pub local_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct IdpRepository {
    pool: PgPool,
}

impl IdpRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list_idp(&self, tenant_id: Uuid) -> DbResult<Vec<TenantIdpConfig>> {
        sqlx::query_as::<_, TenantIdpConfig>(
            "SELECT id, tenant_id, provider, enabled, config, secret_encrypted, created_at, updated_at FROM tenant_idp_configs WHERE tenant_id = $1 ORDER BY provider",
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn get_idp(
        &self,
        tenant_id: Uuid,
        provider: &str,
    ) -> DbResult<Option<TenantIdpConfig>> {
        sqlx::query_as::<_, TenantIdpConfig>(
            "SELECT id, tenant_id, provider, enabled, config, secret_encrypted, created_at, updated_at FROM tenant_idp_configs WHERE tenant_id = $1 AND provider = $2",
        )
        .bind(tenant_id)
        .bind(provider)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn upsert_idp(
        &self,
        tenant_id: Uuid,
        provider: &str,
        enabled: bool,
        config: serde_json::Value,
        secret_encrypted: Option<String>,
    ) -> DbResult<TenantIdpConfig> {
        sqlx::query_as::<_, TenantIdpConfig>(
            r#"
            INSERT INTO tenant_idp_configs (tenant_id, provider, enabled, config, secret_encrypted)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (tenant_id, provider) DO UPDATE
            SET enabled = EXCLUDED.enabled, config = EXCLUDED.config,
                secret_encrypted = COALESCE(EXCLUDED.secret_encrypted, tenant_idp_configs.secret_encrypted),
                updated_at = NOW()
            RETURNING id, tenant_id, provider, enabled, config, secret_encrypted, created_at, updated_at
            "#,
        )
        .bind(tenant_id)
        .bind(provider)
        .bind(enabled)
        .bind(config)
        .bind(secret_encrypted)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn delete_idp(&self, tenant_id: Uuid, provider: &str) -> DbResult<()> {
        sqlx::query("DELETE FROM tenant_idp_configs WHERE tenant_id = $1 AND provider = $2")
            .bind(tenant_id)
            .bind(provider)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn get_scim(&self, tenant_id: Uuid) -> DbResult<Option<TenantScimConfig>> {
        sqlx::query_as::<_, TenantScimConfig>(
            "SELECT tenant_id, enabled, token_hash, token_prefix, last_used_at, created_at, updated_at FROM tenant_scim_configs WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn upsert_scim(&self, tenant_id: Uuid, enabled: bool) -> DbResult<TenantScimConfig> {
        sqlx::query_as::<_, TenantScimConfig>(
            r#"
            INSERT INTO tenant_scim_configs (tenant_id, enabled)
            VALUES ($1, $2)
            ON CONFLICT (tenant_id) DO UPDATE SET enabled = EXCLUDED.enabled, updated_at = NOW()
            RETURNING tenant_id, enabled, token_hash, token_prefix, last_used_at, created_at, updated_at
            "#,
        )
        .bind(tenant_id)
        .bind(enabled)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn set_scim_token(
        &self,
        tenant_id: Uuid,
        token_hash: &str,
        token_prefix: &str,
    ) -> DbResult<TenantScimConfig> {
        sqlx::query_as::<_, TenantScimConfig>(
            r#"
            INSERT INTO tenant_scim_configs (tenant_id, enabled, token_hash, token_prefix)
            VALUES ($1, TRUE, $2, $3)
            ON CONFLICT (tenant_id) DO UPDATE
            SET enabled = TRUE, token_hash = EXCLUDED.token_hash, token_prefix = EXCLUDED.token_prefix, updated_at = NOW()
            RETURNING tenant_id, enabled, token_hash, token_prefix, last_used_at, created_at, updated_at
            "#,
        )
        .bind(tenant_id)
        .bind(token_hash)
        .bind(token_prefix)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn find_scim_by_token_hash(
        &self,
        token_hash: &str,
    ) -> DbResult<Option<TenantScimConfig>> {
        sqlx::query_as::<_, TenantScimConfig>(
            "SELECT tenant_id, enabled, token_hash, token_prefix, last_used_at, created_at, updated_at FROM tenant_scim_configs WHERE token_hash = $1 AND enabled = TRUE",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn touch_scim(&self, tenant_id: Uuid) {
        let _ =
            sqlx::query("UPDATE tenant_scim_configs SET last_used_at = NOW() WHERE tenant_id = $1")
                .bind(tenant_id)
                .execute(&self.pool)
                .await;
    }

    pub async fn find_mapping(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        external_id: &str,
    ) -> DbResult<Option<TenantExternalMapping>> {
        sqlx::query_as::<_, TenantExternalMapping>(
            "SELECT id, tenant_id, provider, resource_type, external_id, local_id, created_at, updated_at FROM tenant_external_mappings WHERE tenant_id = $1 AND provider = $2 AND resource_type = $3 AND external_id = $4",
        )
        .bind(tenant_id)
        .bind(provider)
        .bind(resource_type)
        .bind(external_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn find_mapping_by_local(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        local_id: Uuid,
    ) -> DbResult<Option<TenantExternalMapping>> {
        sqlx::query_as::<_, TenantExternalMapping>(
            "SELECT id, tenant_id, provider, resource_type, external_id, local_id, created_at, updated_at FROM tenant_external_mappings WHERE tenant_id = $1 AND provider = $2 AND resource_type = $3 AND local_id = $4",
        )
        .bind(tenant_id)
        .bind(provider)
        .bind(resource_type)
        .bind(local_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn upsert_mapping(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        external_id: &str,
        local_id: Uuid,
    ) -> DbResult<TenantExternalMapping> {
        sqlx::query_as::<_, TenantExternalMapping>(
            r#"
            INSERT INTO tenant_external_mappings (tenant_id, provider, resource_type, external_id, local_id)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (tenant_id, provider, resource_type, external_id) DO UPDATE
            SET local_id = EXCLUDED.local_id, updated_at = NOW()
            RETURNING id, tenant_id, provider, resource_type, external_id, local_id, created_at, updated_at
            "#,
        )
        .bind(tenant_id)
        .bind(provider)
        .bind(resource_type)
        .bind(external_id)
        .bind(local_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn list_mappings(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
    ) -> DbResult<Vec<TenantExternalMapping>> {
        sqlx::query_as::<_, TenantExternalMapping>(
            "SELECT id, tenant_id, provider, resource_type, external_id, local_id, created_at, updated_at FROM tenant_external_mappings WHERE tenant_id = $1 AND provider = $2 AND resource_type = $3 ORDER BY created_at",
        )
        .bind(tenant_id)
        .bind(provider)
        .bind(resource_type)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn delete_mapping(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        external_id: &str,
    ) -> DbResult<()> {
        sqlx::query("DELETE FROM tenant_external_mappings WHERE tenant_id = $1 AND provider = $2 AND resource_type = $3 AND external_id = $4")
            .bind(tenant_id)
            .bind(provider)
            .bind(resource_type)
            .bind(external_id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

}
