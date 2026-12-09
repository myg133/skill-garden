//! Organization Membership Repository

use sqlx::PgPool;
use uuid::Uuid;

use crate::db::error::{DbError, DbResult};
use crate::models::org_membership::{OrgMemberInfo, OrgMembership, OrgRole};

#[derive(Clone)]
pub struct OrgMembershipRepository {
    pool: PgPool,
}

impl OrgMembershipRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn add_member(
        &self,
        identity_id: Uuid,
        organization_id: Uuid,
        role: OrgRole,
        invited_by: Option<Uuid>,
    ) -> DbResult<OrgMembership> {
        let membership = sqlx::query_as::<_, OrgMembershipRow>(
            r#"
            INSERT INTO org_memberships (identity_id, organization_id, role, invited_by)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (identity_id, organization_id) DO UPDATE SET role = $3, invited_by = $4
            RETURNING id, identity_id, organization_id, role, joined_at, invited_by
            "#,
        )
        .bind(identity_id)
        .bind(organization_id)
        .bind(role.to_string())
        .bind(invited_by)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(membership.into())
    }

    pub async fn remove_member(&self, identity_id: Uuid, organization_id: Uuid) -> DbResult<()> {
        sqlx::query("DELETE FROM org_memberships WHERE identity_id = $1 AND organization_id = $2")
            .bind(identity_id)
            .bind(organization_id)
            .execute(&self.pool)
            .await
            .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(())
    }

    pub async fn get_member(
        &self,
        identity_id: Uuid,
        organization_id: Uuid,
    ) -> DbResult<Option<OrgMembership>> {
        let membership = sqlx::query_as::<_, OrgMembershipRow>(
            r#"
            SELECT id, identity_id, organization_id, role, joined_at, invited_by
            FROM org_memberships
            WHERE identity_id = $1 AND organization_id = $2
            "#,
        )
        .bind(identity_id)
        .bind(organization_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(membership.map(|m| m.into()))
    }

    pub async fn update_role(
        &self,
        identity_id: Uuid,
        organization_id: Uuid,
        role: OrgRole,
    ) -> DbResult<OrgMembership> {
        let membership = sqlx::query_as::<_, OrgMembershipRow>(
            r#"
            UPDATE org_memberships SET role = $1
            WHERE identity_id = $2 AND organization_id = $3
            RETURNING id, identity_id, organization_id, role, joined_at, invited_by
            "#,
        )
        .bind(role.to_string())
        .bind(identity_id)
        .bind(organization_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(membership.into())
    }

    pub async fn list_members(&self, organization_id: Uuid) -> DbResult<Vec<OrgMemberInfo>> {
        let members = sqlx::query_as::<_, OrgMemberInfoRow>(
            r#"
            SELECT
                i.id as identity_id,
                i.username,
                i.email,
                i.display_name,
                i.name,
                i.identity_type,
                om.role,
                om.joined_at
            FROM org_memberships om
            JOIN identities i ON i.id = om.identity_id
            WHERE om.organization_id = $1
            ORDER BY om.joined_at DESC
            "#,
        )
        .bind(organization_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(members.into_iter().map(|m| m.into()).collect())
    }

    /// 获取组织所有成员（包括直接加入和通过 Group 加入的）
    pub async fn list_all_members(&self, organization_id: Uuid) -> DbResult<Vec<OrgMemberInfo>> {
        // 查询所有成员（包括直接加入和通过 Group 加入的）
        let members = sqlx::query_as::<_, OrgAllMemberRow>(
            r#"
            SELECT DISTINCT ON (i.id)
                i.id as identity_id,
                i.username,
                i.email,
                i.display_name,
                i.name,
                i.identity_type,
                COALESCE(om.role, gm.role, 'member') as role,
                COALESCE(om.joined_at, gm.joined_at, NOW()) as joined_at
            FROM identities i
            LEFT JOIN org_memberships om ON i.id = om.identity_id AND om.organization_id = $1
            LEFT JOIN memberships gm ON i.id = gm.identity_id
            LEFT JOIN "groups" g ON gm.group_id = g.id AND g.organization_id = $1
            WHERE om.identity_id IS NOT NULL OR g.id IS NOT NULL
            ORDER BY i.id, COALESCE(om.joined_at, gm.joined_at) DESC NULLS LAST
            "#,
        )
        .bind(organization_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        // 为每个成员查询其所属的分组
        let mut result = Vec::new();
        for member in members {
            // 查询该成员所属的分组
            let groups = sqlx::query_as::<_, GroupInfoRow>(
                r#"
                SELECT g.id, g.name, gm.role
                FROM memberships gm
                JOIN "groups" g ON gm.group_id = g.id
                WHERE gm.identity_id = $1 AND g.organization_id = $2
                "#,
            )
            .bind(member.identity_id)
            .bind(organization_id)
            .fetch_all(&self.pool)
            .await
            .unwrap_or_default();

            let groups_info: Option<Vec<crate::models::org_membership::GroupInfo>> =
                if groups.is_empty() {
                    None
                } else {
                    Some(
                        groups
                            .into_iter()
                            .map(|g| crate::models::org_membership::GroupInfo {
                                id: g.id,
                                name: g.name,
                                role: g.role,
                            })
                            .collect(),
                    )
                };

            result.push(OrgMemberInfo {
                identity_id: member.identity_id,
                username: member.username,
                email: member.email,
                display_name: member.display_name,
                name: member.name,
                identity_type: member.identity_type,
                role: member.role,
                joined_at: member.joined_at,
                groups: groups_info,
            });
        }

        Ok(result)
    }

    pub async fn list_user_organizations(
        &self,
        identity_id: Uuid,
    ) -> DbResult<Vec<(Uuid, String)>> {
        let orgs = sqlx::query_as::<_, OrgSummary>(
            r#"
            SELECT o.id, o.name, om.role
            FROM org_memberships om
            JOIN organizations o ON o.id = om.organization_id
            WHERE om.identity_id = $1
            ORDER BY o.name
            "#,
        )
        .bind(identity_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(orgs.into_iter().map(|o| (o.id, o.role)).collect())
    }

    /// 获取组织所属的租户 ID
    pub async fn get_org_tenant_id(&self, organization_id: Uuid) -> DbResult<Option<Uuid>> {
        sqlx::query_scalar::<_, Uuid>(
            r#"
            SELECT tenant_id FROM organizations WHERE id = $1
            "#,
        )
        .bind(organization_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    /// 列出用户作为成员的所有组织所属的租户 ID（tenant_visible 鉴权用）
    pub async fn list_user_tenant_ids(&self, identity_id: Uuid) -> DbResult<Vec<Uuid>> {
        sqlx::query_scalar::<_, Uuid>(
            r#"
            -- 用户的租户归属 = 组织归属的租户 ∪ 直接授予租户角色的租户。
            -- 只算组织会漏掉「有租户身份但不在任何组织」的用户，
            -- 导致他们看不到 tenant_visible 的技能。
            SELECT DISTINCT tenant_id FROM (
                SELECT o.tenant_id
                  FROM org_memberships om
                  JOIN organizations o ON o.id = om.organization_id
                 WHERE om.identity_id = $1 AND o.tenant_id IS NOT NULL
                UNION
                SELECT tra.tenant_id
                  FROM tenant_role_assignments tra
                 WHERE tra.identity_id = $1
            ) t
            "#,
        )
        .bind(identity_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))
    }

    /// 检查用户是否是指定组织的成员
    pub async fn is_member(&self, identity_id: Uuid, org_id: Uuid) -> DbResult<bool> {
        let result: (bool,) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM org_memberships WHERE identity_id = $1 AND organization_id = $2)",
        )
        .bind(identity_id)
        .bind(org_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(result.0)
    }

    /// 获取用户在组织中的角色名称
    pub async fn get_role(&self, identity_id: Uuid, org_id: Uuid) -> DbResult<Option<String>> {
        let result: Option<(String,)> = sqlx::query_as(
            "SELECT role FROM org_memberships WHERE identity_id = $1 AND organization_id = $2",
        )
        .bind(identity_id)
        .bind(org_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;
        Ok(result.map(|r| r.0))
    }

    /// 列出用户所在的所有组织（含完整信息，用于 API 响应）
    pub async fn list_user_orgs_full(&self, identity_id: Uuid) -> DbResult<Vec<UserOrgInfo>> {
        let orgs = sqlx::query_as::<_, UserOrgInfoRow>(
            r#"
            SELECT o.id, o.name, o.slug, om.role
            FROM org_memberships om
            JOIN organizations o ON o.id = om.organization_id
            WHERE om.identity_id = $1
            ORDER BY o.name
            "#,
        )
        .bind(identity_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DbError::QueryError(e.to_string()))?;

        Ok(orgs
            .into_iter()
            .map(|o| UserOrgInfo {
                id: o.id,
                name: o.name,
                slug: o.slug,
                role: o.role,
            })
            .collect())
    }
}

/// 用户所在组织信息
#[derive(Debug, Clone, serde::Serialize)]
pub struct UserOrgInfo {
    pub id: Uuid,
    pub name: String,
    pub slug: Option<String>,
    pub role: String,
}

#[derive(sqlx::FromRow)]
struct UserOrgInfoRow {
    id: Uuid,
    name: String,
    slug: Option<String>,
    role: String,
}

#[derive(sqlx::FromRow)]
struct OrgMembershipRow {
    id: Uuid,
    identity_id: Uuid,
    organization_id: Uuid,
    role: String,
    joined_at: chrono::DateTime<chrono::Utc>,
    invited_by: Option<Uuid>,
}

impl From<OrgMembershipRow> for OrgMembership {
    fn from(row: OrgMembershipRow) -> Self {
        Self {
            id: row.id,
            identity_id: row.identity_id,
            organization_id: row.organization_id,
            role: OrgRole::from(row.role.as_str()),
            joined_at: row.joined_at,
            invited_by: row.invited_by,
        }
    }
}

#[derive(sqlx::FromRow)]
struct OrgMemberInfoRow {
    identity_id: Uuid,
    username: Option<String>,
    email: Option<String>,
    display_name: Option<String>,
    name: String,
    identity_type: String,
    role: String,
    joined_at: chrono::DateTime<chrono::Utc>,
}

impl From<OrgMemberInfoRow> for OrgMemberInfo {
    fn from(row: OrgMemberInfoRow) -> Self {
        Self {
            identity_id: row.identity_id,
            username: row.username,
            email: row.email,
            display_name: row.display_name,
            name: row.name,
            identity_type: row.identity_type,
            role: row.role,
            joined_at: row.joined_at,
            groups: None,
        }
    }
}

#[derive(sqlx::FromRow)]
struct OrgAllMemberRow {
    identity_id: Uuid,
    username: Option<String>,
    email: Option<String>,
    display_name: Option<String>,
    name: String,
    identity_type: String,
    role: String,
    joined_at: chrono::DateTime<chrono::Utc>,
}

#[derive(sqlx::FromRow)]
struct GroupInfoRow {
    id: Uuid,
    name: String,
    role: String,
}

#[derive(sqlx::FromRow)]
#[allow(dead_code)]
struct OrgSummary {
    id: Uuid,
    name: String,
    role: String,
}
