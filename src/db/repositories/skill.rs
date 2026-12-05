//! Skill repository

use chrono::{DateTime, Utc};
use serde_json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};

const VALID_STATUSES: [&str; 6] = [
    "draft",
    "pending_review",
    "approved",
    "rejected",
    "published",
    "archived",
];

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author_agent_id: String,
    pub author_identity_id: Option<Uuid>,
    pub owner_type: String,
    pub owner_id: Option<Uuid>,
    pub compatibility: String,
    pub content: String,
    pub install_count: i32,
    pub tags: Vec<String>,
    pub dependencies: Vec<String>,
    pub status: String,
    pub git_url: Option<String>,
    pub visibility: String,
    pub tools: Vec<String>,
    pub reviewed_by: Option<Uuid>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub review_comment: Option<String>,
    pub admin_unpublished: bool,
    pub marketplace_status: Option<String>,
    pub pre_marketplace_visibility: Option<String>,
    pub marketplace_delist_reason: Option<String>,
    pub draft_content: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillMetadata {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author_agent_id: String,
    pub author_identity_id: Option<Uuid>,
    pub author_name: Option<String>,
    pub owner_type: String,
    pub owner_id: Option<Uuid>,
    pub install_count: i32,
    pub tags: Vec<String>,
    pub status: String,
    pub git_url: Option<String>,
    pub visibility: String,
    pub reviewed_by: Option<Uuid>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub review_comment: Option<String>,
    pub admin_unpublished: bool,
    pub marketplace_status: Option<String>,
    pub pre_marketplace_visibility: Option<String>,
    pub marketplace_delist_reason: Option<String>,
    pub draft_content: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct StateTransition {
    pub id: Uuid,
    pub skill_id: String,
    pub from_status: Option<String>,
    pub to_status: Option<String>,
    pub market_from: Option<String>,
    pub market_to: Option<String>,
    pub action: String,
    pub actor_id: Option<Uuid>,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// 一次状态迁移的写入参数（市场状态 / 内部状态任一变化时记录）。
pub struct NewStateTransition {
    pub skill_id: String,
    pub from_status: Option<String>,
    pub to_status: Option<String>,
    pub market_from: Option<String>,
    pub market_to: Option<String>,
    pub action: String,
    pub actor_id: Option<Uuid>,
    pub reason: Option<String>,
}

pub struct NewSkill {
    pub tenant_id: Uuid,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author_agent_id: String,
    pub author_identity_id: Option<Uuid>,
    pub owner_type: String,
    pub owner_id: Option<Uuid>,
    pub compatibility: String,
    pub content: String,
    pub tags: Vec<String>,
    pub dependencies: Vec<String>,
    pub status: String,
    pub git_url: Option<String>,
    pub visibility: Option<String>,
    pub tools: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct SkillRepository {
    pool: PgPool,
}

impl SkillRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn create(&self, new_skill: NewSkill) -> DbResult<Skill> {
        let id = format!("skill-{}-{}", new_skill.name, new_skill.version);
        let status = if new_skill.status.is_empty() {
            "draft".to_string()
        } else {
            new_skill.status
        };

        let git_url = new_skill.git_url.clone();
        let visibility = new_skill
            .visibility
            .clone()
            .unwrap_or_else(|| "private".to_string());
        let tools = new_skill.tools.clone().unwrap_or_default();
        let tools_json = serde_json::to_value(&tools).unwrap_or(serde_json::Value::Array(vec![]));

        // 新版本 is_current = true，旧已发布版本也保持 is_current（保证市场用户仍可见）
        // 审核通过并发布后，旧版本 is_current 才设为 false
        sqlx::query("UPDATE skills SET is_current = false WHERE name = $1 AND is_current = true AND status NOT IN ('published')")
            .bind(&new_skill.name)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;

        let skill_row = sqlx::query_as::<_, SkillRow>(
            r#"
            INSERT INTO skills (tenant_id, id, name, description, version, author_agent_id, author_identity_id, owner_type, owner_id, compatibility, content, install_count, status, git_url, visibility, skill_tools, is_current)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 0, $12, $13, $14, $15, true)
            RETURNING id, name, description, version, author_agent_id, author_identity_id, owner_type, owner_id, compatibility, content, install_count, status, git_url, visibility, skill_tools, reviewed_by, reviewed_at, review_comment, admin_unpublished, marketplace_status, pre_marketplace_visibility, marketplace_delist_reason, draft_content, created_at, updated_at
            "#,
        )
        .bind(new_skill.tenant_id)
        .bind(&id)
        .bind(&new_skill.name)
        .bind(&new_skill.description)
        .bind(&new_skill.version)
        .bind(&new_skill.author_agent_id)
        .bind(new_skill.author_identity_id)
        .bind(&new_skill.owner_type)
        .bind(new_skill.owner_id)
        .bind(&new_skill.compatibility)
        .bind(&new_skill.content)
        .bind(&status)
        .bind(&git_url)
        .bind(&visibility)
        .bind(&tools_json)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| {
            if e.to_string().contains("duplicate key") {
                DbError::AlreadyExists(format!("Skill {} already exists", id))
            } else {
                DbError::QueryError(e.to_string())
            }
        })?;

        for tag in &new_skill.tags {
            sqlx::query("INSERT INTO skill_tags (skill_id, tag) VALUES ($1, $2)")
                .bind(&id)
                .bind(tag)
                .execute(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        }

        for dep in &new_skill.dependencies {
            sqlx::query(
                "INSERT INTO skill_dependencies (skill_id, dependency_skill_id) VALUES ($1, $2)",
            )
            .bind(&id)
            .bind(dep)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        }

        Ok(Skill {
            id: skill_row.id,
            name: skill_row.name,
            description: skill_row.description,
            version: skill_row.version,
            author_agent_id: skill_row.author_agent_id,
            author_identity_id: skill_row.author_identity_id,
            owner_type: skill_row.owner_type,
            owner_id: skill_row.owner_id,
            compatibility: skill_row.compatibility,
            content: skill_row.content,
            install_count: skill_row.install_count,
            tags: new_skill.tags,
            dependencies: new_skill.dependencies,
            status: skill_row.status,
            git_url: skill_row.git_url,
            visibility: skill_row.visibility,
            tools: skill_row.tools,
            reviewed_by: skill_row.reviewed_by,
            reviewed_at: skill_row.reviewed_at,
            review_comment: skill_row.review_comment,
            admin_unpublished: skill_row.admin_unpublished,
            marketplace_status: skill_row.marketplace_status,
            pre_marketplace_visibility: skill_row.pre_marketplace_visibility,
            marketplace_delist_reason: skill_row.marketplace_delist_reason,
            draft_content: skill_row.draft_content,
            created_at: skill_row.created_at,
            updated_at: skill_row.updated_at,
        })
    }

    pub async fn find_by_id(&self, skill_id: &str) -> DbResult<Option<Skill>> {
        let skill_row = sqlx::query_as::<_, SkillRow>(
            r#"
            SELECT id, name, description, version, author_agent_id, author_identity_id, owner_type, owner_id, compatibility, content, install_count, status, git_url, visibility, skill_tools, reviewed_by, reviewed_at, review_comment, admin_unpublished, marketplace_status, pre_marketplace_visibility, marketplace_delist_reason, draft_content, created_at, updated_at
            FROM skills WHERE id = $1
            "#,
        )
        .bind(skill_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        match skill_row {
            Some(row) => {
                let tags = self.get_tags(skill_id).await?;
                let dependencies = self.get_dependencies(skill_id).await?;
                Ok(Some(Skill {
                    id: row.id,
                    name: row.name,
                    description: row.description,
                    version: row.version,
                    author_agent_id: row.author_agent_id,
                    author_identity_id: row.author_identity_id,
                    owner_type: row.owner_type,
                    owner_id: row.owner_id,
                    compatibility: row.compatibility,
                    content: row.content,
                    install_count: row.install_count,
                    tags,
                    dependencies,
                    status: row.status,
                    git_url: row.git_url,
                    visibility: row.visibility,
                    tools: row.tools,
                    reviewed_by: row.reviewed_by,
                    reviewed_at: row.reviewed_at,
                    review_comment: row.review_comment,
                    admin_unpublished: row.admin_unpublished,
                    marketplace_status: row.marketplace_status,
                    pre_marketplace_visibility: row.pre_marketplace_visibility,
                    marketplace_delist_reason: row.marketplace_delist_reason,
                    draft_content: row.draft_content,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                }))
            }
            None => Ok(None),
        }
    }

    /// 加载所有 Skill（用于索引重建），仅取 is_current=true 的最新版本
    pub async fn list_all(&self) -> DbResult<Vec<Skill>> {
        let rows = sqlx::query_as::<_, SkillRow>(
            r#"SELECT id, name, description, version, author_agent_id, author_identity_id, owner_type, owner_id, compatibility, content, install_count, status, git_url, visibility, skill_tools, reviewed_by, reviewed_at, review_comment, admin_unpublished, marketplace_status, pre_marketplace_visibility, marketplace_delist_reason, draft_content, created_at, updated_at
               FROM skills WHERE is_current = true ORDER BY created_at DESC"#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        let mut skills = Vec::with_capacity(rows.len());
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            skills.push(Skill {
                id: row.id,
                name: row.name,
                description: row.description,
                version: row.version,
                author_agent_id: row.author_agent_id,
                author_identity_id: row.author_identity_id,
                owner_type: row.owner_type,
                owner_id: row.owner_id,
                compatibility: row.compatibility,
                content: row.content,
                install_count: row.install_count,
                tags,
                dependencies: vec![],
                status: row.status,
                git_url: row.git_url,
                visibility: row.visibility,
                tools: row.tools,
                reviewed_by: row.reviewed_by,
                reviewed_at: row.reviewed_at,
                review_comment: row.review_comment,
                admin_unpublished: row.admin_unpublished,
                marketplace_status: row.marketplace_status,
                pre_marketplace_visibility: row.pre_marketplace_visibility,
                marketplace_delist_reason: row.marketplace_delist_reason,
                draft_content: row.draft_content,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
        }
        Ok(skills)
    }

    pub async fn list(&self, limit: i64, offset: i64) -> DbResult<Vec<SkillMetadata>> {
        self.list_sorted(limit, offset, "created").await
    }

    pub async fn list_sorted(
        &self,
        limit: i64,
        offset: i64,
        sort_by: &str,
    ) -> DbResult<Vec<SkillMetadata>> {
        let order_clause = match sort_by {
            "installs" => "ORDER BY install_count DESC, created_at DESC",
            "name" => "ORDER BY name ASC, created_at DESC",
            "updated" => "ORDER BY updated_at DESC",
            _ => "ORDER BY created_at DESC",
        };

        let query = format!(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id, s.author_identity_id,
                   s.owner_type, s.owner_id, s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE s.status != 'rejected' AND s.is_current = true
            {} LIMIT $1 OFFSET $2
            "#,
            order_clause
        );

        let rows = sqlx::query_as::<_, SkillMetadataRow>(&query)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }

        Ok(results)
    }

    pub async fn count(&self) -> DbResult<i64> {
        let row: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM skills WHERE status != 'rejected' AND is_current = true",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(row.0)
    }

    pub async fn list_by_visibility(
        &self,
        visibility: &str,
        limit: i64,
        offset: i64,
    ) -> DbResult<Vec<SkillMetadata>> {
        let rows = sqlx::query_as::<_, SkillMetadataRow>(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id,
                   s.author_identity_id, s.owner_type, s.owner_id,
                   s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE s.visibility = $1 AND s.status = 'published'
            ORDER BY s.install_count DESC, s.created_at DESC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(visibility)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }

        Ok(results)
    }

    pub async fn list_by_org(&self, org_id: &str) -> DbResult<Vec<SkillMetadata>> {
        let rows = sqlx::query_as::<_, SkillMetadataRow>(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id,
                   s.author_identity_id, s.owner_type, s.owner_id,
                   s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE s.owner_type = 'organization' AND s.owner_id::text = $1
            ORDER BY s.created_at DESC
            "#,
        )
        .bind(org_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }

        Ok(results)
    }

    pub async fn update(
        &self,
        skill_id: &str,
        description: Option<&str>,
        content: Option<&str>,
        tags: Option<Vec<String>>,
        visibility: Option<&str>,
    ) -> DbResult<()> {
        if let Some(desc) = description {
            sqlx::query("UPDATE skills SET description = $1, updated_at = NOW() WHERE id = $2")
                .bind(desc)
                .bind(skill_id)
                .execute(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        }

        if let Some(c) = content {
            sqlx::query("UPDATE skills SET content = $1, updated_at = NOW() WHERE id = $2")
                .bind(c)
                .bind(skill_id)
                .execute(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        }

        if let Some(vis) = visibility {
            sqlx::query("UPDATE skills SET visibility = $1, updated_at = NOW() WHERE id = $2")
                .bind(vis)
                .bind(skill_id)
                .execute(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        }

        if let Some(new_tags) = tags {
            sqlx::query("DELETE FROM skill_tags WHERE skill_id = $1")
                .bind(skill_id)
                .execute(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;

            for tag in &new_tags {
                sqlx::query("INSERT INTO skill_tags (skill_id, tag) VALUES ($1, $2)")
                    .bind(skill_id)
                    .bind(tag)
                    .execute(&self.pool)
                    .await
                    .map_err(|e| DbError::QueryError(e.to_string()))?;
            }

            sqlx::query("UPDATE skills SET updated_at = NOW() WHERE id = $1")
                .bind(skill_id)
                .execute(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        }

        Ok(())
    }

    pub async fn delete(&self, skill_id: &str) -> DbResult<()> {
        sqlx::query("DELETE FROM skills WHERE id = $1")
            .bind(skill_id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn increment_install_count(&self, skill_id: &str) -> DbResult<()> {
        sqlx::query("UPDATE skills SET install_count = install_count + 1 WHERE id = $1")
            .bind(skill_id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    /// 按 name + version 递增安装计数。
    ///
    /// 这是安装计数的唯一落点：下载 token 在 REST 下载 handler 中被消费
    /// （token 单次使用，因此同一安装只会计数一次）。MCP/CLI 的 install
    /// 最终都通过该下载路径获取产物，不再各自计数。
    pub async fn increment_install_count_for(&self, name: &str, version: &str) -> DbResult<()> {
        sqlx::query(
            "UPDATE skills SET install_count = install_count + 1 WHERE name = $1 AND version = $2",
        )
        .bind(name)
        .bind(version)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    /// 记录一次成功完成的状态迁移（市场状态与/或内部状态）。
    pub async fn record_transition(&self, transition: &NewStateTransition) -> DbResult<()> {
        sqlx::query(
            "INSERT INTO skill_state_transitions \
             (skill_id, from_status, to_status, market_from, market_to, action, actor_id, reason) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&transition.skill_id)
        .bind(&transition.from_status)
        .bind(&transition.to_status)
        .bind(&transition.market_from)
        .bind(&transition.market_to)
        .bind(&transition.action)
        .bind(transition.actor_id)
        .bind(&transition.reason)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    /// 按时间倒序查询某个 Skill 的状态迁移历史。
    pub async fn list_transitions(
        &self,
        skill_id: &str,
        limit: i64,
        offset: i64,
    ) -> DbResult<Vec<StateTransition>> {
        let rows = sqlx::query_as::<_, StateTransition>(
            r#"
            SELECT id, skill_id, from_status, to_status, market_from, market_to,
                   action, actor_id, reason, created_at
            FROM skill_state_transitions
            WHERE skill_id = $1
            ORDER BY created_at DESC, id DESC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(skill_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(rows)
    }

    /// 按名称查找最新版本（按 created_at DESC 取第一条）
    pub async fn get_tenant_id(&self, skill_id: &str) -> DbResult<Option<Uuid>> {
        let row: Option<(Option<Uuid>,)> =
            sqlx::query_as("SELECT tenant_id FROM skills WHERE id = $1")
                .bind(skill_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(row.and_then(|r| r.0))
    }

    pub async fn find_by_name_version(&self, name: &str, version: &str) -> DbResult<Option<Skill>> {
        let row = sqlx::query_as::<_, SkillRow>(
            r#"
            SELECT id, name, description, version, author_agent_id, author_identity_id, owner_type, owner_id, compatibility, content, install_count, status, git_url, visibility, skill_tools, reviewed_by, reviewed_at, review_comment, admin_unpublished, marketplace_status, pre_marketplace_visibility, marketplace_delist_reason, draft_content, created_at, updated_at
            FROM skills WHERE name = $1 AND version = $2
            ORDER BY created_at DESC LIMIT 1
            "#,
        )
        .bind(name)
        .bind(version)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        match row {
            Some(row) => {
                let tags = self.get_tags(&row.id).await?;
                Ok(Some(Skill {
                    id: row.id,
                    name: row.name,
                    description: row.description,
                    version: row.version,
                    author_agent_id: row.author_agent_id,
                    author_identity_id: row.author_identity_id,
                    owner_type: row.owner_type,
                    owner_id: row.owner_id,
                    compatibility: row.compatibility,
                    content: row.content,
                    install_count: row.install_count,
                    tags,
                    dependencies: vec![],
                    status: row.status,
                    git_url: row.git_url,
                    visibility: row.visibility,
                    tools: row.tools,
                    reviewed_by: row.reviewed_by,
                    reviewed_at: row.reviewed_at,
                    review_comment: row.review_comment,
                    admin_unpublished: row.admin_unpublished,
                    marketplace_status: row.marketplace_status,
                    pre_marketplace_visibility: row.pre_marketplace_visibility,
                    marketplace_delist_reason: row.marketplace_delist_reason,
                    draft_content: row.draft_content,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                }))
            }
            None => Ok(None),
        }
    }

    pub async fn find_latest_by_name(&self, name: &str) -> DbResult<Option<Skill>> {
        let row = sqlx::query_as::<_, SkillRow>(
            r#"
            SELECT id, name, description, version, author_agent_id, author_identity_id, owner_type, owner_id, compatibility, content, install_count, status, git_url, visibility, skill_tools, reviewed_by, reviewed_at, review_comment, admin_unpublished, marketplace_status, pre_marketplace_visibility, marketplace_delist_reason, draft_content, created_at, updated_at
            FROM skills WHERE name = $1
            ORDER BY created_at DESC LIMIT 1
            "#,
        )
        .bind(name)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        match row {
            Some(row) => {
                let tags = self.get_tags(&row.id).await?;
                Ok(Some(Skill {
                    id: row.id,
                    name: row.name,
                    description: row.description,
                    version: row.version,
                    author_agent_id: row.author_agent_id,
                    author_identity_id: row.author_identity_id,
                    owner_type: row.owner_type,
                    owner_id: row.owner_id,
                    compatibility: row.compatibility,
                    content: row.content,
                    install_count: row.install_count,
                    tags,
                    dependencies: vec![],
                    status: row.status,
                    git_url: row.git_url,
                    visibility: row.visibility,
                    tools: row.tools,
                    reviewed_by: row.reviewed_by,
                    reviewed_at: row.reviewed_at,
                    review_comment: row.review_comment,
                    admin_unpublished: row.admin_unpublished,
                    marketplace_status: row.marketplace_status,
                    pre_marketplace_visibility: row.pre_marketplace_visibility,
                    marketplace_delist_reason: row.marketplace_delist_reason,
                    draft_content: row.draft_content,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                }))
            }
            None => Ok(None),
        }
    }

    pub async fn list_by_name(&self, name: &str) -> DbResult<Vec<SkillMetadata>> {
        let rows = sqlx::query_as::<_, SkillMetadataRow>(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id, s.author_identity_id,
                   s.owner_type, s.owner_id, s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE s.name = $1
            ORDER BY s.created_at DESC
            "#,
        )
        .bind(name)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }
        Ok(results)
    }

    /// 更新 skill 状态（统一 status 字段，替代原来的 status + review_status）
    /// reviewed_by 和 review_comment 用于审批/驳回时记录审核信息
    pub async fn update_status(
        &self,
        skill_id: &str,
        status: &str,
        reviewed_by: Option<Uuid>,
        review_comment: Option<&str>,
    ) -> DbResult<()> {
        if !VALID_STATUSES.contains(&status) {
            return Err(DbError::ValidationError(format!(
                "Invalid status: {}",
                status
            )));
        }

        let result = sqlx::query(
            "UPDATE skills SET status = $1, reviewed_by = COALESCE($2, reviewed_by), reviewed_at = CASE WHEN $2 IS NOT NULL THEN NOW() ELSE reviewed_at END, review_comment = COALESCE($3, review_comment), updated_at = NOW() WHERE id = $4",
        )
        .bind(status)
        .bind(reviewed_by)
        .bind(review_comment)
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        if result.rows_affected() == 0 {
            return Err(DbError::NotFound(format!("Skill {} not found", skill_id)));
        }
        Ok(())
    }

    /// 条件状态更新：仅当当前状态为 `from` 时才迁移到 `to`。
    ///
    /// 返回 `Ok(false)` 表示状态已被其他请求改变（未更新任何行），
    /// 调用方应把并发产生的 tag/版本记录视为共享资源，不要清理。
    pub async fn transition_status(
        &self,
        skill_id: &str,
        from: &str,
        to: &str,
        reviewed_by: Option<Uuid>,
        review_comment: Option<&str>,
    ) -> DbResult<bool> {
        if !VALID_STATUSES.contains(&to) {
            return Err(DbError::ValidationError(format!("Invalid status: {}", to)));
        }

        let result = sqlx::query(
            "UPDATE skills SET status = $1, reviewed_by = COALESCE($2, reviewed_by), reviewed_at = CASE WHEN $2 IS NOT NULL THEN NOW() ELSE reviewed_at END, review_comment = COALESCE($3, review_comment), updated_at = NOW() WHERE id = $4 AND status = $5",
        )
        .bind(to)
        .bind(reviewed_by)
        .bind(review_comment)
        .bind(skill_id)
        .bind(from)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 发布已审批的技能：状态与可见性在同一事务内切换，并下线同名的旧版本。
    ///
    /// 仅当技能仍为 `approved` 时才更新；返回 `Ok(false)` 表示状态已被并发改变，
    /// 此时不产生任何写入。
    pub async fn publish_approved_skill(
        &self,
        skill_id: &str,
        name: &str,
        visibility: &str,
    ) -> DbResult<bool> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;

        let result = sqlx::query(
            "UPDATE skills SET status = 'published', visibility = $1, is_current = true, updated_at = NOW() WHERE id = $2 AND status = 'approved'",
        )
        .bind(visibility)
        .bind(skill_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        if result.rows_affected() == 0 {
            return Ok(false);
        }

        sqlx::query(
            "UPDATE skills SET is_current = false WHERE name = $1 AND is_current = true AND id != $2",
        )
        .bind(name)
        .bind(skill_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(true)
    }

    /// 管理员上架到市场：状态、市场状态、可见性与旧版本下线在同一事务内完成。
    ///
    /// 仅当技能当前未 listed 时才更新；返回 `Ok(false)` 表示已被并发上架，
    /// 此时不产生任何写入。`pre_visibility` 保存上架前的可见性，供下架时恢复。
    pub async fn admin_publish_skill(
        &self,
        skill_id: &str,
        name: &str,
        pre_visibility: &str,
    ) -> DbResult<bool> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;

        let result = sqlx::query(
            "UPDATE skills SET status = 'published', marketplace_status = 'listed', visibility = 'marketplace', pre_marketplace_visibility = $1, is_current = true, updated_at = NOW() WHERE id = $2 AND marketplace_status IS DISTINCT FROM 'listed'",
        )
        .bind(pre_visibility)
        .bind(skill_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        if result.rows_affected() == 0 {
            return Ok(false);
        }

        sqlx::query(
            "UPDATE skills SET is_current = false WHERE name = $1 AND is_current = true AND id != $2",
        )
        .bind(name)
        .bind(skill_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(true)
    }

    // =========================================================================
    // 市场状态机：每个动作一条带 `WHERE` 期望状态的条件 UPDATE（或一个事务）。
    //
    // 返回 `Ok(false)` 表示没有行满足期望状态（已被并发修改或状态非法），
    // 调用方应映射为 409 Conflict，且此时不会产生任何写入。
    // 迁移规则见 `marketplace_state::MarketplaceAction`。
    // =========================================================================

    /// 提交市场审核：`NULL/rejected/delisted/unlisted -> pending_review`。
    /// 同一条 SQL 保存提交前的可见性，供驳回/下架时恢复。
    pub async fn submit_to_marketplace(
        &self,
        skill_id: &str,
        pre_visibility: Option<&str>,
    ) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'pending_review', pre_marketplace_visibility = $1, updated_at = NOW() \
             WHERE id = $2 AND (marketplace_status IS NULL OR marketplace_status IN ('rejected', 'delisted', 'unlisted'))",
        )
        .bind(pre_visibility)
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 市场审核通过：`pending_review -> listed`，同时设置可见性为 marketplace。
    pub async fn approve_marketplace(&self, skill_id: &str) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'listed', visibility = 'marketplace', updated_at = NOW() \
             WHERE id = $1 AND marketplace_status = 'pending_review'",
        )
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 市场审核驳回：`pending_review -> rejected`，恢复提交前可见性（默认 private）。
    ///
    /// 可见性直接从同一行的 `pre_marketplace_visibility` 列读取，避免调用方
    /// 传入的旧快照与并发写入不一致。
    pub async fn reject_marketplace(&self, skill_id: &str) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'rejected', visibility = COALESCE(pre_marketplace_visibility, 'private'), updated_at = NOW() \
             WHERE id = $1 AND marketplace_status = 'pending_review'",
        )
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 作者申请下架：`listed -> pending_delist`，原因写入独立列
    /// `marketplace_delist_reason`（`review_comment` 仅保留审核意见）。
    pub async fn request_marketplace_delist(
        &self,
        skill_id: &str,
        reason: Option<&str>,
    ) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'pending_delist', marketplace_delist_reason = $1, updated_at = NOW() \
             WHERE id = $2 AND marketplace_status = 'listed'",
        )
        .bind(reason)
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 批准下架申请：`pending_delist -> delisted`，恢复提交前可见性（默认 private）。
    ///
    /// 可见性从同一行的 `pre_marketplace_visibility` 列读取。
    pub async fn approve_marketplace_delist(&self, skill_id: &str) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'delisted', visibility = COALESCE(pre_marketplace_visibility, 'private'), updated_at = NOW() \
             WHERE id = $1 AND marketplace_status = 'pending_delist'",
        )
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 驳回下架申请：`pending_delist -> listed`。
    pub async fn reject_marketplace_delist(&self, skill_id: &str) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'listed', updated_at = NOW() \
             WHERE id = $1 AND marketplace_status = 'pending_delist'",
        )
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 直接下架（owner/admin）：`listed -> delisted`，恢复提交前可见性（默认 private）。
    ///
    /// 与「批准下架」共用同一目标状态与副作用，避免多套重复实现漂移。
    pub async fn delist_marketplace(&self, skill_id: &str) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'delisted', visibility = COALESCE(pre_marketplace_visibility, 'private'), updated_at = NOW() \
             WHERE id = $1 AND marketplace_status = 'listed'",
        )
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 重新上架：`delisted/unlisted -> listed`，设置可见性为 marketplace，
    /// 并清空上一轮下架留下的 `marketplace_delist_reason`（review_comment 一并清理）。
    pub async fn relist_marketplace(&self, skill_id: &str) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'listed', visibility = 'marketplace', marketplace_delist_reason = NULL, review_comment = NULL, updated_at = NOW() \
             WHERE id = $1 AND marketplace_status IN ('delisted', 'unlisted')",
        )
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 开始内容更新：`listed/pending_update -> pending_update`，同一条 SQL 写入草稿。
    pub async fn begin_marketplace_update(
        &self,
        skill_id: &str,
        draft: &serde_json::Value,
    ) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'pending_update', draft_content = $1, updated_at = NOW() \
             WHERE id = $2 AND marketplace_status IN ('listed', 'pending_update')",
        )
        .bind(draft)
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 批准内容更新：在事务中锁定 `pending_update` 行，应用草稿的
    /// description/content/tags（重建 skill_tags），并置回 listed、清空草稿。
    /// 草稿中缺失的字段保持原值。
    ///
    /// 无 `pending_update` 行时返回 `Ok(false)`，不产生任何写入。
    pub async fn approve_marketplace_update(&self, skill_id: &str) -> DbResult<bool> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;

        let row = sqlx::query_scalar::<_, Option<serde_json::Value>>(
            "SELECT draft_content FROM skills WHERE id = $1 AND marketplace_status = 'pending_update' FOR UPDATE",
        )
        .bind(skill_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let Some(draft) = row else {
            tx.rollback()
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
            return Ok(false);
        };

        if let Some(draft) = draft {
            let patch = crate::db::repositories::marketplace_state::DraftPatch::from_json(&draft);

            // description/content 与状态迁移同事务；缺失的字段保持原值。
            if patch.description.is_some() || patch.content.is_some() {
                sqlx::query(
                    "UPDATE skills SET description = COALESCE($1, description), content = COALESCE($2, content), updated_at = NOW() WHERE id = $3",
                )
                .bind(patch.description)
                .bind(patch.content)
                .bind(skill_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
            }

            if patch.tags.is_some() {
                sqlx::query("DELETE FROM skill_tags WHERE skill_id = $1")
                    .bind(skill_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| DbError::QueryError(e.to_string()))?;

                for tag in patch.tag_names() {
                    sqlx::query(
                        "INSERT INTO skill_tags (skill_id, tag) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    )
                    .bind(skill_id)
                    .bind(tag)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| DbError::QueryError(e.to_string()))?;
                }
            }
        }

        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'listed', draft_content = NULL, updated_at = NOW() \
             WHERE id = $1 AND marketplace_status = 'pending_update'",
        )
        .bind(skill_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        if result.rows_affected() == 0 {
            tx.rollback()
                .await
                .map_err(|e| DbError::QueryError(e.to_string()))?;
            return Ok(false);
        }

        tx.commit()
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(true)
    }

    /// 放弃内容更新（驳回/作者取消）：`pending_update -> listed` 并清空草稿。
    pub async fn discard_marketplace_update(&self, skill_id: &str) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE skills SET marketplace_status = 'listed', draft_content = NULL, updated_at = NOW() \
             WHERE id = $1 AND marketplace_status = 'pending_update'",
        )
        .bind(skill_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    /// 按市场状态列出 Skill（用于市场审核队列等）
    pub async fn list_by_marketplace_status(
        &self,
        marketplace_status: &str,
        limit: i64,
        offset: i64,
    ) -> DbResult<Vec<SkillMetadata>> {
        let rows = sqlx::query_as::<_, SkillMetadataRow>(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id,
                   s.author_identity_id, s.owner_type, s.owner_id,
                   s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE s.marketplace_status = $1
            ORDER BY s.created_at DESC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(marketplace_status)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }
        Ok(results)
    }

    /// 列出市场的上架 Skill（用于公开市场页面）
    /// 新逻辑：status=published AND marketplace_status='listed'
    pub async fn list_marketplace_listed(
        &self,
        limit: i64,
        offset: i64,
    ) -> DbResult<Vec<SkillMetadata>> {
        let rows = sqlx::query_as::<_, SkillMetadataRow>(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id,
                   s.author_identity_id, s.owner_type, s.owner_id,
                   s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE s.status = 'published' AND s.marketplace_status = 'listed'
            ORDER BY s.install_count DESC, s.created_at DESC
            LIMIT $1 OFFSET $2
            "#,
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }
        Ok(results)
    }

    /// 列出用户自己创建的 Skill（owner_type=user 且 owner_id 或 author_identity_id 匹配）
    pub async fn list_by_owner(&self, identity_id: Uuid) -> DbResult<Vec<SkillMetadata>> {
        let rows = sqlx::query_as::<_, SkillMetadataRow>(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id, s.author_identity_id,
                   s.owner_type, s.owner_id, s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE s.owner_type = 'user'
              AND (s.owner_id = $1 OR s.author_identity_id = $1)
            ORDER BY s.created_at DESC
            "#,
        )
        .bind(identity_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }
        Ok(results)
    }

    /// 列出用户可访问的 Skill（个人 + 所在组织 + 市场公开）
    pub async fn list_user_accessible(
        &self,
        identity_id: Uuid,
        org_ids: &[Uuid],
        limit: i64,
        offset: i64,
    ) -> DbResult<Vec<SkillMetadata>> {
        if org_ids.is_empty() {
            let rows = sqlx::query_as::<_, SkillMetadataRow>(
                r#"
                SELECT s.id, s.name, s.description, s.version, s.author_agent_id, s.author_identity_id,
                       s.owner_type, s.owner_id, s.install_count, s.status, s.git_url, s.visibility,
                       s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                       s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                       COALESCE(i.display_name, i.username, i.name) AS author_name
                FROM skills s
                LEFT JOIN identities i ON i.id = s.author_identity_id
                WHERE (s.owner_type = 'user' AND (s.owner_id = $1 OR s.author_identity_id = $1))
                   OR (s.status = 'published' AND s.visibility = 'marketplace')
                ORDER BY s.created_at DESC
                LIMIT $2 OFFSET $3
                "#,
            )
            .bind(identity_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;

            let mut results = Vec::new();
            for row in rows {
                let tags = self.get_tags(&row.id).await?;
                results.push(self.build_metadata(row, tags));
            }
            return Ok(results);
        }

        let org_ids_str: Vec<String> = org_ids.iter().map(|id| id.to_string()).collect();
        let query = format!(
            r#"
            SELECT s.id, s.name, s.description, s.version, s.author_agent_id, s.author_identity_id,
                   s.owner_type, s.owner_id, s.install_count, s.status, s.git_url, s.visibility,
                   s.reviewed_by, s.reviewed_at, s.review_comment, s.admin_unpublished,
                   s.marketplace_status, s.pre_marketplace_visibility, s.marketplace_delist_reason, s.draft_content, s.is_current, s.created_at, s.updated_at,
                   COALESCE(i.display_name, i.username, i.name) AS author_name
            FROM skills s
            LEFT JOIN identities i ON i.id = s.author_identity_id
            WHERE (s.owner_type = 'user' AND (s.owner_id = $1 OR s.author_identity_id = $1))
               OR (s.owner_type = 'organization' AND s.owner_id::text = ANY($2))
               OR (s.status = 'published' AND s.visibility = 'marketplace')
            ORDER BY s.created_at DESC
            LIMIT $3 OFFSET $4
            "#
        );

        let rows = sqlx::query_as::<_, SkillMetadataRow>(&query)
            .bind(identity_id)
            .bind(&org_ids_str)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            let tags = self.get_tags(&row.id).await?;
            results.push(self.build_metadata(row, tags));
        }
        Ok(results)
    }

    fn build_metadata(&self, row: SkillMetadataRow, tags: Vec<String>) -> SkillMetadata {
        SkillMetadata {
            id: row.id,
            name: row.name,
            description: row.description,
            version: row.version,
            author_agent_id: row.author_agent_id,
            author_identity_id: row.author_identity_id,
            author_name: row.author_name,
            owner_type: row.owner_type,
            owner_id: row.owner_id,
            install_count: row.install_count,
            tags,
            status: row.status,
            git_url: row.git_url,
            visibility: row.visibility,
            reviewed_by: row.reviewed_by,
            reviewed_at: row.reviewed_at,
            review_comment: row.review_comment,
            admin_unpublished: row.admin_unpublished,
            marketplace_status: row.marketplace_status,
            pre_marketplace_visibility: row.pre_marketplace_visibility,
            marketplace_delist_reason: row.marketplace_delist_reason,
            draft_content: row.draft_content,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }

    pub async fn get_tags(&self, skill_id: &str) -> DbResult<Vec<String>> {
        let tags: Vec<(String,)> = sqlx::query_as("SELECT tag FROM skill_tags WHERE skill_id = $1")
            .bind(skill_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(tags.into_iter().map(|(t,)| t).collect())
    }

    async fn get_dependencies(&self, skill_id: &str) -> DbResult<Vec<String>> {
        let deps: Vec<(String,)> = sqlx::query_as(
            "SELECT dependency_skill_id FROM skill_dependencies WHERE skill_id = $1",
        )
        .bind(skill_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(deps.into_iter().map(|(d,)| d).collect())
    }

    /// 批量查询 Skill 元数据（仅过滤所需字段，不含 content/tags/dependencies）
    pub async fn find_meta_by_ids(&self, ids: &[&str]) -> DbResult<Vec<SkillMetadataRow>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let placeholders: Vec<String> = ids
            .iter()
            .enumerate()
            .map(|(i, _)| format!("${}", i + 1))
            .collect();
        let sql = format!(
            r#"SELECT s.id, s.name, s.description, s.version, s.author_agent_id, s.author_identity_id,
                      i.display_name AS author_name, s.owner_type, s.owner_id, s.install_count,
                      s.status, s.git_url, s.visibility, s.reviewed_by, s.reviewed_at, s.review_comment,
                      s.admin_unpublished, s.marketplace_status, s.pre_marketplace_visibility,
                      s.marketplace_delist_reason, s.draft_content, true AS is_current,
                      s.created_at, s.updated_at
               FROM skills s
               LEFT JOIN identities i ON s.author_identity_id = i.id
               WHERE s.id IN ({})
               ORDER BY s.created_at DESC"#,
            placeholders.join(", ")
        );
        let mut query = sqlx::query_as::<_, SkillMetadataRow>(&sql);
        for id in ids {
            query = query.bind(*id);
        }
        query
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))
    }
}

#[derive(sqlx::FromRow)]
struct SkillRow {
    id: String,
    name: String,
    description: String,
    version: String,
    author_agent_id: String,
    author_identity_id: Option<Uuid>,
    owner_type: String,
    owner_id: Option<Uuid>,
    compatibility: String,
    content: String,
    install_count: i32,
    status: String,
    git_url: Option<String>,
    visibility: String,
    #[sqlx(rename = "skill_tools", json)]
    tools: Vec<String>,
    reviewed_by: Option<Uuid>,
    reviewed_at: Option<DateTime<Utc>>,
    review_comment: Option<String>,
    admin_unpublished: bool,
    marketplace_status: Option<String>,
    pre_marketplace_visibility: Option<String>,
    marketplace_delist_reason: Option<String>,
    draft_content: Option<serde_json::Value>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
#[allow(dead_code)]
pub struct SkillMetadataRow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author_agent_id: String,
    pub author_identity_id: Option<Uuid>,
    pub author_name: Option<String>,
    pub owner_type: String,
    pub owner_id: Option<Uuid>,
    pub install_count: i32,
    pub status: String,
    pub git_url: Option<String>,
    pub visibility: String,
    pub reviewed_by: Option<Uuid>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub review_comment: Option<String>,
    pub admin_unpublished: bool,
    pub marketplace_status: Option<String>,
    pub pre_marketplace_visibility: Option<String>,
    pub marketplace_delist_reason: Option<String>,
    pub draft_content: Option<serde_json::Value>,
    pub is_current: Option<bool>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
