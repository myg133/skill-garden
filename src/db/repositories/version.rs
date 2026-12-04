//! Skill Version repository

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillVersion {
    pub id: Uuid,
    pub skill_name: String,
    pub version: String,
    pub git_commit_hash: Option<String>,
    pub git_tag: Option<String>,
    pub changelog: Option<String>,
    pub file_count: i32,
    pub total_size_bytes: i64,
    pub uploaded_by: Option<Uuid>,
    pub git_remote_url: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NewSkillVersion {
    pub skill_name: String,
    pub version: String,
    pub git_commit_hash: Option<String>,
    pub git_tag: Option<String>,
    pub changelog: Option<String>,
    pub file_count: i32,
    pub total_size_bytes: i64,
    pub uploaded_by: Option<Uuid>,
    pub git_remote_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VersionRepository {
    pool: PgPool,
}

impl VersionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, new_version: NewSkillVersion) -> DbResult<SkillVersion> {
        let id = Uuid::new_v4();
        let row = sqlx::query_as::<_, SkillVersionRow>(
            r#"
            INSERT INTO skill_versions (id, skill_name, version, git_commit_hash, git_tag, changelog, file_count, total_size_bytes, uploaded_by, git_remote_url)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            RETURNING id, skill_name, version, git_commit_hash, git_tag, changelog, file_count, total_size_bytes, uploaded_by, git_remote_url, created_at
            "#,
        )
        .bind(id)
        .bind(&new_version.skill_name)
        .bind(&new_version.version)
        .bind(&new_version.git_commit_hash)
        .bind(&new_version.git_tag)
        .bind(&new_version.changelog)
        .bind(new_version.file_count)
        .bind(new_version.total_size_bytes)
        .bind(new_version.uploaded_by)
        .bind(&new_version.git_remote_url)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| {
            if e.to_string().contains("duplicate key") {
                DbError::AlreadyExists(format!(
                    "Version {} for skill {} already exists",
                    new_version.version, new_version.skill_name
                ))
            } else {
                DbError::QueryError(e.to_string())
            }
        })?;

        Ok(row.into())
    }

    pub async fn list_by_name(
        &self,
        skill_name: &str,
        limit: i64,
        offset: i64,
    ) -> DbResult<Vec<SkillVersion>> {
        let rows = sqlx::query_as::<_, SkillVersionRow>(
            r#"SELECT id, skill_name, version, git_commit_hash, git_tag, changelog, file_count, total_size_bytes, uploaded_by, git_remote_url, created_at
               FROM skill_versions WHERE skill_name = $1
               ORDER BY created_at DESC LIMIT $2 OFFSET $3"#,
        )
        .bind(skill_name)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn find_by_name_and_version(
        &self,
        skill_name: &str,
        version: &str,
    ) -> DbResult<Option<SkillVersion>> {
        let row = sqlx::query_as::<_, SkillVersionRow>(
            r#"SELECT id, skill_name, version, git_commit_hash, git_tag, changelog, file_count, total_size_bytes, uploaded_by, git_remote_url, created_at
               FROM skill_versions WHERE skill_name = $1 AND version = $2"#,
        )
        .bind(skill_name)
        .bind(version)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(row.map(Into::into))
    }

    /// 审批落库：版本记录已存在时只补 `git_tag`，不存在才创建。
    ///
    /// 回退流程（`rollback_version_commit_only`）会先写入 git_tag 为 NULL 的版本行，
    /// 审批通过时直接 create 会撞 UNIQUE(skill_name, version)。返回记录及是否本次新建，
    /// 供调用方在失败时只清理本次副作用。
    pub async fn upsert_approved_version(
        &self,
        new_version: NewSkillVersion,
    ) -> DbResult<(SkillVersion, bool)> {
        if self
            .find_by_name_and_version(&new_version.skill_name, &new_version.version)
            .await?
            .is_some()
        {
            let updated = self
                .update_git_tag(
                    &new_version.skill_name,
                    &new_version.version,
                    new_version.git_tag.as_deref(),
                )
                .await?
                .ok_or_else(|| version_disappeared(&new_version))?;
            return Ok((updated, false));
        }

        match self.create(new_version.clone()).await {
            Ok(version) => Ok((version, true)),
            // 并发审批：另一个请求先写入了记录，补 tag 即可
            Err(DbError::AlreadyExists(_)) => {
                let updated = self
                    .update_git_tag(
                        &new_version.skill_name,
                        &new_version.version,
                        new_version.git_tag.as_deref(),
                    )
                    .await?
                    .ok_or_else(|| version_disappeared(&new_version))?;
                Ok((updated, false))
            }
            Err(e) => Err(e),
        }
    }

    /// 更新版本记录的 `git_tag`（审批成功补 tag / 失败回滚旧值使用）
    pub async fn update_git_tag(
        &self,
        skill_name: &str,
        version: &str,
        git_tag: Option<&str>,
    ) -> DbResult<Option<SkillVersion>> {
        let row = sqlx::query_as::<_, SkillVersionRow>(
            r#"UPDATE skill_versions SET git_tag = $1
               WHERE skill_name = $2 AND version = $3
               RETURNING id, skill_name, version, git_commit_hash, git_tag, changelog, file_count, total_size_bytes, uploaded_by, git_remote_url, created_at"#,
        )
        .bind(git_tag)
        .bind(skill_name)
        .bind(version)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(row.map(Into::into))
    }

    /// 删除指定版本的记录（审批失败回滚清理用）
    pub async fn delete_by_name_and_version(
        &self,
        skill_name: &str,
        version: &str,
    ) -> DbResult<()> {
        sqlx::query("DELETE FROM skill_versions WHERE skill_name = $1 AND version = $2")
            .bind(skill_name)
            .bind(version)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn get_latest_version(&self, skill_name: &str) -> DbResult<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as(
            r#"SELECT version FROM skill_versions WHERE skill_name = $1 ORDER BY created_at DESC LIMIT 1"#,
        )
        .bind(skill_name)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(row.map(|r| r.0))
    }
}

fn version_disappeared(new_version: &NewSkillVersion) -> DbError {
    DbError::NotFound(format!(
        "Version {} for skill {} disappeared during approval",
        new_version.version, new_version.skill_name
    ))
}

#[derive(sqlx::FromRow)]
struct SkillVersionRow {
    id: Uuid,
    skill_name: String,
    version: String,
    git_commit_hash: Option<String>,
    git_tag: Option<String>,
    changelog: Option<String>,
    file_count: i32,
    total_size_bytes: i64,
    uploaded_by: Option<Uuid>,
    git_remote_url: Option<String>,
    created_at: DateTime<Utc>,
}

impl From<SkillVersionRow> for SkillVersion {
    fn from(row: SkillVersionRow) -> Self {
        Self {
            id: row.id,
            skill_name: row.skill_name,
            version: row.version,
            git_commit_hash: row.git_commit_hash,
            git_tag: row.git_tag,
            changelog: row.changelog,
            file_count: row.file_count,
            total_size_bytes: row.total_size_bytes,
            uploaded_by: row.uploaded_by,
            git_remote_url: row.git_remote_url,
            created_at: row.created_at,
        }
    }
}
