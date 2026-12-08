//! Identity Repository

use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};
use crate::models::identity::{
    Identity, IdentityStatus, IdentityType, IdentityUpdate, NewIdentity,
};

#[derive(Clone)]
pub struct IdentityRepository {
    pool: PgPool,
}

impl IdentityRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, new_identity: NewIdentity) -> DbResult<Identity> {
        let metadata = new_identity.metadata.unwrap_or(serde_json::json!({}));
        let username = new_identity
            .username
            .clone()
            .unwrap_or_else(|| new_identity.name.clone());
        let display_name = new_identity
            .display_name
            .clone()
            .unwrap_or_else(|| new_identity.name.clone());

        let identity = sqlx::query_as::<_, IdentityRow>(
            r#"
            INSERT INTO identities (identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, metadata)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            "#,
        )
        .bind(new_identity.identity_type.to_string())
        .bind(&username)
        .bind(&display_name)
        .bind(&new_identity.external_id)
        .bind(&new_identity.name)
        .bind(&new_identity.email)
        .bind(&new_identity.avatar_url)
        .bind(&new_identity.password_hash)
        .bind(&metadata)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identity.into())
    }

    pub async fn find_by_id(&self, id: Uuid) -> DbResult<Option<Identity>> {
        let identity = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            FROM identities WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identity.map(|i| i.into()))
    }

    pub async fn find_by_username(&self, username: &str) -> DbResult<Option<Identity>> {
        let identity = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            FROM identities WHERE username = $1
            "#,
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identity.map(|i| i.into()))
    }

    pub async fn find_by_email(&self, email: &str) -> DbResult<Option<Identity>> {
        let identity = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            FROM identities WHERE email = $1
            "#,
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identity.map(|i| i.into()))
    }

    pub async fn find_by_external_id(&self, external_id: &str) -> DbResult<Option<Identity>> {
        let identity = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            FROM identities WHERE external_id = $1
            "#,
        )
        .bind(external_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identity.map(|i| i.into()))
    }

    pub async fn list_all(
        &self,
        limit: i64,
        offset: i64,
        identity_type: Option<&str>,
    ) -> DbResult<Vec<Identity>> {
        let identities = match identity_type {
            Some(t) => {
                sqlx::query_as::<_, IdentityRow>(
                    r#"
                    SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
                    FROM identities
                    WHERE identity_type = $1
                    ORDER BY created_at DESC
                    LIMIT $2 OFFSET $3
                    "#,
                )
                .bind(t)
                .bind(limit)
                .bind(offset)
                .fetch_all(&self.pool)
                .await
            }
            None => {
                sqlx::query_as::<_, IdentityRow>(
                    r#"
                    SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
                    FROM identities
                    ORDER BY created_at DESC
                    LIMIT $1 OFFSET $2
                    "#,
                )
                .bind(limit)
                .bind(offset)
                .fetch_all(&self.pool)
                .await
            }
        }
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identities.into_iter().map(|i| i.into()).collect())
    }

    pub async fn list_all_by_tenant(
        &self,
        tenant_id: Uuid,
        limit: i64,
        offset: i64,
        identity_type: Option<&str>,
    ) -> DbResult<Vec<Identity>> {
        let identities = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT i.id, i.identity_type, i.username, i.display_name, i.external_id,
                   i.name, i.email, i.avatar_url, i.password_hash, i.is_system_admin,
                   i.status, i.metadata, i.created_at, i.updated_at
            FROM identities i
            WHERE ($1::text IS NULL OR i.identity_type = $1)
              AND (
                EXISTS (
                    SELECT 1 FROM org_memberships om
                    JOIN organizations o ON o.id = om.organization_id
                    WHERE om.identity_id = i.id AND o.tenant_id = $2
                )
                OR EXISTS (
                    SELECT 1 FROM tenant_role_assignments tra
                    WHERE tra.identity_id = i.id AND tra.tenant_id = $2
                )
              )
            ORDER BY i.created_at DESC
            LIMIT $3 OFFSET $4
            "#,
        )
        .bind(identity_type)
        .bind(tenant_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identities.into_iter().map(|i| i.into()).collect())
    }

    pub async fn update(&self, id: Uuid, update: IdentityUpdate) -> DbResult<Identity> {
        let current = self
            .find_by_id(id)
            .await?
            .ok_or_else(|| DbError::NotFound("Identity not found".to_string()))?;

        let name = update.name.unwrap_or(current.name.clone());
        let display_name = update.display_name.or(current.display_name);
        let email = update.email.or(current.email);
        let avatar_url = update.avatar_url.or(current.avatar_url);
        let password_hash = update.password_hash.or(current.password_hash);
        let status = update.status.unwrap_or(current.status);
        let metadata = update.metadata.unwrap_or(current.metadata);

        let identity = sqlx::query_as::<_, IdentityRow>(
            r#"
            UPDATE identities
            SET name = $1, display_name = $2, email = $3, avatar_url = $4, password_hash = $5, status = $6, metadata = $7, updated_at = NOW()
            WHERE id = $8
            RETURNING id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            "#,
        )
        .bind(&name)
        .bind(&display_name)
        .bind(&email)
        .bind(&avatar_url)
        .bind(&password_hash)
        .bind(status.to_string())
        .bind(&metadata)
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identity.into())
    }

    pub async fn delete(&self, id: Uuid) -> DbResult<()> {
        sqlx::query("DELETE FROM identities WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn exists(&self, id: Uuid) -> DbResult<bool> {
        let result: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM identities WHERE id = $1)")
                .bind(id)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(result)
    }

    /// Total number of identities (used for license quota checks)
    pub async fn count(&self) -> DbResult<i64> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM identities")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(row.0)
    }

    /// Number of human user identities (used for license user quota checks)
    pub async fn count_users(&self) -> DbResult<i64> {
        let row: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM identities WHERE identity_type = 'user'")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(row.0)
    }

    /// 搜索身份（按名字/邮箱/username 模糊匹配）
    /// 按调用者可访问的租户范围搜索身份，避免跨租户泄露用户信息。
    /// 归属判定口径与访问模型一致：直接租户角色，或经组织成员关系派生的租户。
    pub async fn search_in_tenants(
        &self,
        query: &str,
        limit: i64,
        tenant_ids: &[Uuid],
    ) -> DbResult<Vec<Identity>> {
        let search_pattern = format!("%{}%", query.to_lowercase());
        let identities = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            FROM identities i
            WHERE i.status = 'active'
              AND (
                LOWER(i.name) LIKE $1
                OR LOWER(i.username) LIKE $1
                OR LOWER(i.email) LIKE $1
                OR LOWER(i.display_name) LIKE $1
              )
              AND (
                EXISTS (
                    SELECT 1 FROM tenant_role_assignments tra
                    WHERE tra.identity_id = i.id AND tra.tenant_id = ANY($3)
                )
                OR EXISTS (
                    SELECT 1 FROM org_memberships om
                    JOIN organizations o ON o.id = om.organization_id
                    WHERE om.identity_id = i.id AND o.tenant_id = ANY($3)
                )
              )
            ORDER BY i.name ASC
            LIMIT $2
            "#,
        )
        .bind(&search_pattern)
        .bind(limit)
        .bind(tenant_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identities.into_iter().map(|i| i.into()).collect())
    }

    pub async fn search(&self, query: &str, limit: i64) -> DbResult<Vec<Identity>> {
        let search_pattern = format!("%{}%", query.to_lowercase());
        let identities = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT id, identity_type, username, display_name, external_id, name, email, avatar_url, password_hash, is_system_admin, status, metadata, created_at, updated_at
            FROM identities
            WHERE status = 'active'
              AND (
                  LOWER(name) LIKE $1
                  OR LOWER(username) LIKE $1
                  OR LOWER(email) LIKE $1
                  OR LOWER(display_name) LIKE $1
              )
            ORDER BY name ASC
            LIMIT $2
            "#,
        )
        .bind(&search_pattern)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identities.into_iter().map(|i| i.into()).collect())
    }

    /// 带关键词过滤的分页查询（姓名 / 用户名 / 邮箱）。
    ///
    /// 与 `list_all_by_tenant` 的区别：支持 `q`，用于「分页 + 搜索」的列表页；
    /// `tenant_id` 为 None 时不限租户（超级管理员视角）。
    pub async fn list_filtered(
        &self,
        limit: i64,
        offset: i64,
        tenant_id: Option<Uuid>,
        q: &str,
    ) -> DbResult<Vec<Identity>> {
        let pattern = format!("%{}%", q.trim().to_lowercase());
        let identities = sqlx::query_as::<_, IdentityRow>(
            r#"
            SELECT i.id, i.identity_type, i.username, i.display_name, i.external_id,
                   i.name, i.email, i.avatar_url, i.password_hash, i.is_system_admin,
                   i.status, i.metadata, i.created_at, i.updated_at
            FROM identities i
            WHERE (
                    $1::uuid IS NULL
                    OR EXISTS (
                        SELECT 1 FROM org_memberships om
                        JOIN organizations o ON o.id = om.organization_id
                        WHERE om.identity_id = i.id AND o.tenant_id = $1
                    )
                    OR EXISTS (
                        SELECT 1 FROM tenant_role_assignments tra
                        WHERE tra.identity_id = i.id AND tra.tenant_id = $1
                    )
                  )
              AND (
                    LOWER(i.name) LIKE $2
                    OR LOWER(COALESCE(i.username, '')) LIKE $2
                    OR LOWER(COALESCE(i.email, '')) LIKE $2
                  )
            ORDER BY i.created_at DESC
            LIMIT $3 OFFSET $4
            "#,
        )
        .bind(tenant_id)
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(identities.into_iter().map(|r| r.into()).collect())
    }
}

#[derive(sqlx::FromRow)]
struct IdentityRow {
    id: Uuid,
    identity_type: String,
    username: Option<String>,
    display_name: Option<String>,
    external_id: Option<String>,
    name: String,
    email: Option<String>,
    avatar_url: Option<String>,
    password_hash: Option<String>,
    is_system_admin: bool,
    status: String,
    metadata: serde_json::Value,
    created_at: chrono::DateTime<Utc>,
    updated_at: chrono::DateTime<Utc>,
}

impl From<IdentityRow> for Identity {
    fn from(row: IdentityRow) -> Self {
        Self {
            id: row.id,
            identity_type: IdentityType::from(row.identity_type.as_str()),
            username: row.username,
            display_name: row.display_name,
            external_id: row.external_id,
            name: row.name,
            email: row.email,
            avatar_url: row.avatar_url,
            password_hash: row.password_hash,
            is_system_admin: row.is_system_admin,
            status: IdentityStatus::from(row.status.as_str()),
            metadata: row.metadata,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}
