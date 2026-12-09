//! Skill Policy data model

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPolicy {
    pub id: Uuid,
    pub org_id: Uuid,
    pub skill_id: Uuid,
    pub visibility: Visibility,
    pub allowed_agents: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
// API 与数据库统一使用 snake_case（private / group_visible / org_visible /
// tenant_visible / marketplace / shared）。之前按 Rust 变体名序列化成
// PascalCase，前端拿到的值对不上选项，导致可见性弹窗显示为「未选中」。
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Private,
    GroupVisible,  // 分组内可见
    OrgVisible,    // 组织内可见
    TenantVisible, // 租户内可见
    Marketplace,   // 市场可见（所有人）
    Shared,
}

impl Default for Visibility {
    fn default() -> Self {
        Visibility::OrgVisible
    }
}

impl Visibility {
    /// 数据库/API 中使用的可见性字符串
    pub fn as_str(&self) -> &'static str {
        match self {
            Visibility::Private => "private",
            Visibility::GroupVisible => "group_visible",
            Visibility::OrgVisible => "org_visible",
            Visibility::TenantVisible => "tenant_visible",
            Visibility::Marketplace => "marketplace",
            Visibility::Shared => "shared",
        }
    }
}

impl From<&str> for Visibility {
    fn from(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "private" => Visibility::Private,
            "group_visible" | "groupvisible" => Visibility::GroupVisible,
            "org_visible" | "orgvisible" => Visibility::OrgVisible,
            "tenant_visible" | "tenantvisible" => Visibility::TenantVisible,
            "marketplace" => Visibility::Marketplace,
            "shared" => Visibility::Shared,
            _ => Visibility::OrgVisible,
        }
    }
}

impl SkillPolicy {
    pub fn new(org_id: Uuid, skill_id: Uuid) -> Self {
        Self {
            id: Uuid::new_v4(),
            org_id,
            skill_id,
            visibility: Visibility::OrgVisible,
            allowed_agents: Vec::new(),
            created_at: Utc::now(),
        }
    }
}
