//! API Key Repository

use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};
use crate::models::api_key::{ApiKey, ApiKeyListItem, ApiKeyStatus, CreateApiKeyRequest};

#[derive(Clone)]
pub struct ApiKeyRepository {
    pool: PgPool,
}

impl ApiKeyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(
        &self,
        request: CreateApiKeyRequest,
        key_hash: &str,
        key_prefix: &str,
    ) -> DbResult<ApiKey> {
        let scopes_json = serde_json::to_value(&request.scopes).unwrap_or(serde_json::json!([]));

        let api_key = sqlx::query_as::<_, ApiKeyRow>(
            r#"
            INSERT INTO api_keys (identity_id, organization_id, key_hash, key_prefix, name, scopes, rate_limit, expires_at, tenant_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                    COALESCE($9, (SELECT tenant_id FROM organizations WHERE id = $2)))
            RETURNING id, identity_id, organization_id, tenant_id, key_hash, key_prefix, name, scopes, rate_limit, status, expires_at, created_at, last_used_at
            "#,
        )
        .bind(request.identity_id)
        .bind(request.organization_id)
        .bind(key_hash)
        .bind(key_prefix)
        .bind(&request.name)
        .bind(&scopes_json)
        .bind(request.rate_limit)
        .bind(&request.expires_at)
        .bind(request.tenant_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(api_key.into())
    }

    pub async fn find_by_id(&self, id: Uuid) -> DbResult<Option<ApiKey>> {
        let api_key = sqlx::query_as::<_, ApiKeyRow>(
            r#"
            SELECT id, identity_id, organization_id, tenant_id, key_hash, key_prefix, name, scopes, rate_limit, status, expires_at, created_at, last_used_at
            FROM api_keys WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(api_key.map(|k| k.into()))
    }

    pub async fn find_by_key_hash(&self, key_hash: &str) -> DbResult<Option<ApiKey>> {
        let api_key = sqlx::query_as::<_, ApiKeyRow>(
            r#"
            SELECT id, identity_id, organization_id, tenant_id, key_hash, key_prefix, name, scopes, rate_limit, status, expires_at, created_at, last_used_at
            FROM api_keys WHERE key_hash = $1
            "#,
        )
        .bind(key_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(api_key.map(|k| k.into()))
    }

    pub async fn list_by_identity(&self, identity_id: Uuid) -> DbResult<Vec<ApiKey>> {
        let keys = sqlx::query_as::<_, ApiKeyRow>(
            r#"
            SELECT id, identity_id, organization_id, tenant_id, key_hash, key_prefix, name, scopes, rate_limit, status, expires_at, created_at, last_used_at
            FROM api_keys
            WHERE identity_id = $1 AND status != 'revoked'
            ORDER BY created_at DESC
            "#,
        )
        .bind(identity_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(keys.into_iter().map(|k| k.into()).collect())
    }

    pub async fn list_by_organization(&self, organization_id: Uuid) -> DbResult<Vec<ApiKey>> {
        let keys = sqlx::query_as::<_, ApiKeyRow>(
            r#"
            SELECT id, identity_id, organization_id, tenant_id, key_hash, key_prefix, name, scopes, rate_limit, status, expires_at, created_at, last_used_at
            FROM api_keys
            WHERE organization_id = $1
            ORDER BY created_at DESC
            "#,
        )
        .bind(organization_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(keys.into_iter().map(|k| k.into()).collect())
    }

    pub async fn list(&self) -> DbResult<Vec<ApiKey>> {
        let keys = sqlx::query_as::<_, ApiKeyRow>(
            r#"
            SELECT id, identity_id, organization_id, tenant_id, key_hash, key_prefix, name, scopes, rate_limit, status, expires_at, created_at, last_used_at
            FROM api_keys
            ORDER BY created_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(keys.into_iter().map(|k| k.into()).collect())
    }

    pub async fn list_with_names(&self) -> DbResult<Vec<ApiKeyListItem>> {
        let rows = sqlx::query_as::<_, ApiKeyWithNamesRow>(
            r#"
            SELECT
                ak.id, ak.identity_id, ak.organization_id,
                ak.key_prefix, ak.name, ak.scopes,
                ak.rate_limit, ak.status, ak.expires_at, ak.created_at, ak.last_used_at,
                COALESCE(i.display_name, i.username, i.name) AS identity_name,
                o.name AS organization_name
            FROM api_keys ak
            LEFT JOIN identities i ON i.id = ak.identity_id
            LEFT JOIN organizations o ON o.id = ak.organization_id
            ORDER BY ak.created_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    pub async fn list_with_names_by_tenant(
        &self,
        tenant_id: Uuid,
    ) -> DbResult<Vec<ApiKeyListItem>> {
        let rows = sqlx::query_as::<_, ApiKeyWithNamesRow>(
            r#"
            SELECT
                ak.id, ak.identity_id, ak.organization_id,
                ak.key_prefix, ak.name, ak.scopes,
                ak.rate_limit, ak.status, ak.expires_at, ak.created_at, ak.last_used_at,
                COALESCE(i.display_name, i.username, i.name) AS identity_name,
                o.name AS organization_name
            FROM api_keys ak
            LEFT JOIN identities i ON i.id = ak.identity_id
            LEFT JOIN organizations o ON o.id = ak.organization_id
            WHERE ak.tenant_id = $1
            ORDER BY ak.created_at DESC
            "#,
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    pub async fn list_with_names_by_identity(
        &self,
        identity_id: Uuid,
    ) -> DbResult<Vec<ApiKeyListItem>> {
        let rows = sqlx::query_as::<_, ApiKeyWithNamesRow>(
            r#"
            SELECT
                ak.id, ak.identity_id, ak.organization_id,
                ak.key_prefix, ak.name, ak.scopes,
                ak.rate_limit, ak.status, ak.expires_at, ak.created_at, ak.last_used_at,
                COALESCE(i.display_name, i.username, i.name) AS identity_name,
                o.name AS organization_name
            FROM api_keys ak
            LEFT JOIN identities i ON i.id = ak.identity_id
            LEFT JOIN organizations o ON o.id = ak.organization_id
            WHERE ak.identity_id = $1 AND ak.status != 'revoked'
            ORDER BY ak.created_at DESC
            "#,
        )
        .bind(identity_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    pub async fn list_with_names_by_organization(
        &self,
        organization_id: Uuid,
    ) -> DbResult<Vec<ApiKeyListItem>> {
        let rows = sqlx::query_as::<_, ApiKeyWithNamesRow>(
            r#"
            SELECT
                ak.id, ak.identity_id, ak.organization_id,
                ak.key_prefix, ak.name, ak.scopes,
                ak.rate_limit, ak.status, ak.expires_at, ak.created_at, ak.last_used_at,
                COALESCE(i.display_name, i.username, i.name) AS identity_name,
                o.name AS organization_name
            FROM api_keys ak
            LEFT JOIN identities i ON i.id = ak.identity_id
            LEFT JOIN organizations o ON o.id = ak.organization_id
            WHERE ak.organization_id = $1
            ORDER BY ak.created_at DESC
            "#,
        )
        .bind(organization_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    pub async fn revoke(&self, id: Uuid) -> DbResult<()> {
        sqlx::query("UPDATE api_keys SET status = 'revoked' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn disable(&self, id: Uuid) -> DbResult<()> {
        sqlx::query("UPDATE api_keys SET status = 'disabled' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn enable(&self, id: Uuid) -> DbResult<()> {
        sqlx::query("UPDATE api_keys SET status = 'active' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn update_last_used(&self, id: Uuid) -> DbResult<()> {
        sqlx::query("UPDATE api_keys SET last_used_at = NOW() WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn delete(&self, id: Uuid) -> DbResult<()> {
        sqlx::query("DELETE FROM api_keys WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }
}

#[derive(sqlx::FromRow)]
struct ApiKeyWithNamesRow {
    id: Uuid,
    identity_id: Uuid,
    organization_id: Option<Uuid>,
    tenant_id: Option<Uuid>,
    key_prefix: String,
    name: Option<String>,
    scopes: serde_json::Value,
    rate_limit: i32,
    status: String,
    expires_at: Option<chrono::DateTime<Utc>>,
    created_at: chrono::DateTime<Utc>,
    last_used_at: Option<chrono::DateTime<Utc>>,
    identity_name: Option<String>,
    organization_name: Option<String>,
}

impl From<ApiKeyWithNamesRow> for ApiKeyListItem {
    fn from(row: ApiKeyWithNamesRow) -> Self {
        let scopes: Vec<String> = serde_json::from_value(row.scopes).unwrap_or_default();
        Self {
            id: row.id,
            identity_id: row.identity_id,
            identity_name: row.identity_name,
            organization_id: row.organization_id,
            organization_name: row.organization_name,
            key_prefix: row.key_prefix,
            name: row.name,
            scopes,
            rate_limit: row.rate_limit,
            status: ApiKeyStatus::from(row.status.as_str()),
            expires_at: row.expires_at,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ApiKeyRow {
    id: Uuid,
    identity_id: Uuid,
    organization_id: Option<Uuid>,
    tenant_id: Option<Uuid>,
    key_hash: String,
    key_prefix: String,
    name: Option<String>,
    scopes: serde_json::Value,
    rate_limit: i32,
    status: String,
    expires_at: Option<chrono::DateTime<Utc>>,
    created_at: chrono::DateTime<Utc>,
    last_used_at: Option<chrono::DateTime<Utc>>,
}

impl From<ApiKeyRow> for ApiKey {
    fn from(row: ApiKeyRow) -> Self {
        let scopes: Vec<String> = serde_json::from_value(row.scopes).unwrap_or_default();
        Self {
            id: row.id,
            identity_id: row.identity_id,
            organization_id: row.organization_id,
            tenant_id: row.tenant_id,
            key_hash: row.key_hash,
            key_prefix: row.key_prefix,
            name: row.name,
            scopes,
            rate_limit: row.rate_limit,
            status: ApiKeyStatus::from(row.status.as_str()),
            expires_at: row.expires_at,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        }
    }
}
