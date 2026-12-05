//! Single-use SSO correlation state.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SsoAuthState {
    pub state: String,
    pub tenant_id: Uuid,
    pub provider: String,
    pub code_verifier: Option<String>,
    pub nonce: Option<String>,
    pub redirect_to: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct SsoStateRepository {
    pool: PgPool,
}

impl SsoStateRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(
        &self,
        state: &str,
        tenant_id: Uuid,
        provider: &str,
        code_verifier: Option<&str>,
        nonce: Option<&str>,
        redirect_to: Option<&str>,
        ttl_seconds: i64,
    ) -> DbResult<()> {
        sqlx::query(
            "INSERT INTO sso_auth_states (state, tenant_id, provider, code_verifier, nonce, redirect_to, expires_at) VALUES ($1,$2,$3,$4,$5,$6, NOW() + ($7 || ' seconds')::interval)",
        )
        .bind(state)
        .bind(tenant_id)
        .bind(provider)
        .bind(code_verifier)
        .bind(nonce)
        .bind(redirect_to)
        .bind(ttl_seconds.to_string())
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn take(&self, state: &str) -> DbResult<Option<SsoAuthState>> {
        sqlx::query_as::<_, SsoAuthState>(
            "DELETE FROM sso_auth_states WHERE state = $1 AND expires_at > NOW() RETURNING state, tenant_id, provider, code_verifier, nonce, redirect_to, expires_at, created_at",
        )
        .bind(state)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    pub async fn purge_expired(&self) -> DbResult<u64> {
        let result = sqlx::query("DELETE FROM sso_auth_states WHERE expires_at <= NOW()")
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(result.rows_affected())
    }
}
