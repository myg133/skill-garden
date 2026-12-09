//! Evaluation repository

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};

#[derive(Debug, Clone)]
pub struct Evaluation {
    pub id: Uuid,
    pub skill_id: String,
    pub agent_id: String,
    pub success: bool,
    pub duration_ms: i64,
    pub error_type: Option<String>,
    pub tags: Vec<String>,
    /// 评分（1–5），可选
    pub rating: Option<i16>,
    pub timestamp: DateTime<Utc>,
}

pub struct NewEvaluation {
    pub skill_id: String,
    pub agent_id: String,
    pub success: bool,
    pub duration_ms: i64,
    pub error_type: Option<String>,
    pub tags: Vec<String>,
    /// 评分（1–5），可选；只上报成功/失败时为空
    pub rating: Option<i16>,
}

#[derive(Debug, Clone)]
pub struct SkillStats {
    pub skill_id: String,
    pub success_rate: f64,
    pub avg_duration_ms: i64,
    pub total_evaluations: i32,
    pub unique_agents: i32,
    pub confidence: f64,
    /// 平均评分（1–5）；无评分时为 None
    pub rating: Option<f64>,
    /// 参与评分的评价条数
    pub rating_count: i32,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EvaluationRepository {
    pool: PgPool,
}

impl EvaluationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, new_eval: NewEvaluation) -> DbResult<Evaluation> {
        let id = Uuid::new_v4();

        // tenant/organization 直接从 Skill 归属推导（组织 Skill 才有值）：
        // personal Skill 保持 NULL，组织 Skill 取 owner_id + organizations.tenant_id。
        let row = sqlx::query_as::<_, EvaluationRow>(
            r#"
            INSERT INTO evaluations (
                id, skill_id, agent_id, success, duration_ms, error_type, tags, rating,
                organization_id, tenant_id
            )
            VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8,
                (SELECT s.owner_id FROM skills s
                 WHERE s.id = $2 AND s.owner_type = 'organization'),
                (SELECT o.tenant_id FROM skills s
                 JOIN organizations o ON o.id = s.owner_id
                 WHERE s.id = $2 AND s.owner_type = 'organization')
            )
            RETURNING id, skill_id, agent_id, success, duration_ms, error_type, tags, rating, timestamp
            "#,
        )
        .bind(id)
        .bind(&new_eval.skill_id)
        .bind(&new_eval.agent_id)
        .bind(new_eval.success)
        .bind(new_eval.duration_ms)
        .bind(&new_eval.error_type)
        .bind(&new_eval.tags)
        .bind(new_eval.rating)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(row.into())
    }

    pub async fn get_stats(&self, skill_id: &str) -> DbResult<SkillStats> {
        let stats_row = sqlx::query_as::<_, StatsRow>(
            r#"
            SELECT
                COUNT(*) as total,
                COUNT(*) FILTER (WHERE success = true) as success_count,
                AVG(duration_ms)::float8 as avg_duration,
                COUNT(DISTINCT agent_id) as unique_agents,
            AVG(rating)::float8 as avg_rating,
            COUNT(rating) as rating_count
            FROM evaluations
            WHERE skill_id = $1
            "#,
        )
        .bind(skill_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        let tags = self.get_top_tags(skill_id).await?;

        let success_rate = if stats_row.total > 0 {
            stats_row.success_count as f64 / stats_row.total as f64
        } else {
            0.0
        };

        let avg_duration = stats_row.avg_duration.unwrap_or(0.0) as i64;

        let confidence = self.calculate_confidence(stats_row.total);

        // PostgreSQL COUNT 返回 INT8，公开统计结构使用 i32，超界时饱和而非回绕。
        let rating = stats_row.avg_rating.map(|v| (v * 10.0).round() / 10.0);
        let rating_count = i32::try_from(stats_row.rating_count).unwrap_or(i32::MAX);

        let total_evaluations = i32::try_from(stats_row.total).unwrap_or(i32::MAX);
        let unique_agents = i32::try_from(stats_row.unique_agents).unwrap_or(i32::MAX);

        Ok(SkillStats {
            skill_id: skill_id.to_string(),
            success_rate,
            avg_duration_ms: avg_duration,
            total_evaluations,
            unique_agents,
            confidence,
            rating,
            rating_count,
            tags,
        })
    }

    pub async fn find_by_id(&self, id: Uuid) -> DbResult<Option<Evaluation>> {
        let row = sqlx::query_as::<_, EvaluationRow>(
            r#"
            SELECT id, skill_id, agent_id, success, duration_ms, error_type, tags, rating, timestamp
            FROM evaluations
            WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(row.map(|r| r.into()))
    }

    pub async fn delete_by_id(&self, id: Uuid) -> DbResult<()> {
        sqlx::query("DELETE FROM evaluations WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn list_by_skill(&self, skill_id: &str, limit: i64) -> DbResult<Vec<Evaluation>> {
        let rows = sqlx::query_as::<_, EvaluationRow>(
            r#"
            SELECT id, skill_id, agent_id, success, duration_ms, error_type, tags, rating, timestamp
            FROM evaluations
            WHERE skill_id = $1
            ORDER BY timestamp DESC
            LIMIT $2
            "#,
        )
        .bind(skill_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    async fn get_top_tags(&self, skill_id: &str) -> DbResult<Vec<String>> {
        let tags: Vec<(String, i64)> = sqlx::query_as(
            r#"
            SELECT tag, COUNT(*) as cnt
            FROM evaluations, UNNEST(evaluations.tags) as tag
            WHERE skill_id = $1
            GROUP BY tag
            ORDER BY cnt DESC
            LIMIT 5
            "#,
        )
        .bind(skill_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(tags.into_iter().map(|(t, _)| t).collect())
    }

    fn calculate_confidence(&self, total: i64) -> f64 {
        if total < 3 {
            total as f64 / 3.0
        } else if total > 10 {
            1.0
        } else {
            (total as f64 - 3.0) / 7.0 + 0.5
        }
    }

    /// 按 Skill 聚合评分：返回 (平均分, 评价数)。
    ///
    /// 只统计打过分（rating IS NOT NULL）的评价；未打分的仍计入 get_stats 的成功率。
    pub async fn ratings_by_skill(
        &self,
    ) -> DbResult<std::collections::HashMap<String, (f64, i64)>> {
        let rows: Vec<(String, f64, i64)> = sqlx::query_as(
            r#"
                SELECT skill_id, AVG(rating)::float8, COUNT(*)::int8
                  FROM evaluations
                 WHERE rating IS NOT NULL
                 GROUP BY skill_id
                "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(rows
            .into_iter()
            .map(|(id, avg, count)| (id, (avg, count)))
            .collect())
    }
}

#[derive(sqlx::FromRow)]
struct EvaluationRow {
    id: Uuid,
    skill_id: String,
    agent_id: String,
    success: bool,
    duration_ms: i64,
    error_type: Option<String>,
    tags: Vec<String>,
    rating: Option<i16>,
    timestamp: DateTime<Utc>,
}

impl From<EvaluationRow> for Evaluation {
    fn from(row: EvaluationRow) -> Self {
        Self {
            id: row.id,
            skill_id: row.skill_id,
            agent_id: row.agent_id,
            success: row.success,
            duration_ms: row.duration_ms,
            error_type: row.error_type,
            tags: row.tags,
            rating: row.rating,
            timestamp: row.timestamp,
        }
    }
}

#[derive(sqlx::FromRow)]
struct StatsRow {
    total: i64,
    success_count: i64,
    avg_duration: Option<f64>,
    unique_agents: i64,
    avg_rating: Option<f64>,
    rating_count: i64,
}
