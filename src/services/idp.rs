//! Tenant-scoped identity provider (SSO) and SCIM configuration.

use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::repositories::idp::{
    IdpRepository, TenantExternalMapping, TenantIdpConfig, TenantScimConfig,
};
use crate::models::error::AppError;
use crate::utils::secrets;

#[derive(Clone)]
pub struct IdentityProviderService {
    repo: IdpRepository,
    key: [u8; 32],
}

impl IdentityProviderService {
    pub fn new(pool: PgPool) -> Self {
        let key = secrets::load_key().unwrap_or_else(|e| {
            tracing::warn!("IdP secret encryption key unavailable: {}", e);
            [0u8; 32]
        });
        Self {
            repo: IdpRepository::new(pool),
            key,
        }
    }

    pub async fn list_public(&self, tenant_id: Uuid) -> Result<Vec<serde_json::Value>, AppError> {
        let rows = self
            .repo
            .list_idp(tenant_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(rows.into_iter().map(|r| public_config(&r)).collect())
    }

    pub async fn save(
        &self,
        tenant_id: Uuid,
        provider: &str,
        enabled: bool,
        config: serde_json::Value,
        secret: Option<&str>,
    ) -> Result<serde_json::Value, AppError> {
        if !matches!(provider, "oidc" | "oauth2" | "saml") {
            return Err(AppError::ValidationError(
                "provider must be oidc, oauth2, or saml".to_string(),
            ));
        }
        let encrypted = match secret {
            Some(value) if !value.is_empty() => Some(
                secrets::encrypt(value, &self.key)
                    .map_err(|e| AppError::InternalError(format!("encrypt secret: {e}")))?,
            ),
            _ => None,
        };
        let row = self
            .repo
            .upsert_idp(tenant_id, provider, enabled, config, encrypted)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(public_config(&row))
    }

    pub async fn delete(&self, tenant_id: Uuid, provider: &str) -> Result<(), AppError> {
        self.repo
            .delete_idp(tenant_id, provider)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

    pub async fn decrypted_secret(&self, tenant_id: Uuid, provider: &str) -> Option<String> {
        let row = self
            .repo
            .get_idp(tenant_id, provider)
            .await
            .ok()
            .flatten()?;
        let encrypted = row.secret_encrypted?;
        secrets::decrypt(&encrypted, &self.key).ok()
    }

    pub async fn get_enabled(&self, tenant_id: Uuid, provider: &str) -> Option<TenantIdpConfig> {
        let row = self
            .repo
            .get_idp(tenant_id, provider)
            .await
            .ok()
            .flatten()?;
        row.enabled.then_some(row)
    }

    pub async fn scim_public(&self, tenant_id: Uuid) -> Result<serde_json::Value, AppError> {
        let row = self
            .repo
            .get_scim(tenant_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(match row {
            Some(c) => serde_json::json!({
                "enabled": c.enabled,
                "token_prefix": c.token_prefix,
                "last_used_at": c.last_used_at,
                "has_token": c.token_hash.is_some(),
            }),
            None => serde_json::json!({
                "enabled": false,
                "token_prefix": null,
                "last_used_at": null,
                "has_token": false,
            }),
        })
    }

    pub async fn set_scim_enabled(
        &self,
        tenant_id: Uuid,
        enabled: bool,
    ) -> Result<serde_json::Value, AppError> {
        let row = self
            .repo
            .upsert_scim(tenant_id, enabled)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(serde_json::json!({
            "enabled": row.enabled,
            "token_prefix": row.token_prefix,
            "last_used_at": row.last_used_at,
            "has_token": row.token_hash.is_some(),
        }))
    }

    pub async fn rotate_scim_token(&self, tenant_id: Uuid) -> Result<String, AppError> {
        let raw = format!("scim_{}", Uuid::new_v4().simple());
        let hash = hash_token(&raw);
        let prefix = raw.chars().take(9).collect::<String>();
        self.repo
            .set_scim_token(tenant_id, &hash, &prefix)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(raw)
    }

    pub async fn authenticate_scim(&self, raw_token: &str) -> Option<Uuid> {
        let hash = hash_token(raw_token);
        let row = self
            .repo
            .find_scim_by_token_hash(&hash)
            .await
            .ok()
            .flatten()?;
        self.repo.touch_scim(row.tenant_id).await;
        Some(row.tenant_id)
    }

    pub async fn scim_config(&self, tenant_id: Uuid) -> Option<TenantScimConfig> {
        self.repo.get_scim(tenant_id).await.ok().flatten()
    }

    pub async fn mapping(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        external_id: &str,
    ) -> Option<TenantExternalMapping> {
        self.repo
            .find_mapping(tenant_id, provider, resource_type, external_id)
            .await
            .ok()
            .flatten()
    }

    pub async fn mapping_by_local(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        local_id: Uuid,
    ) -> Option<TenantExternalMapping> {
        self.repo
            .find_mapping_by_local(tenant_id, provider, resource_type, local_id)
            .await
            .ok()
            .flatten()
    }

    pub async fn upsert_mapping(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        external_id: &str,
        local_id: Uuid,
    ) -> Result<(), AppError> {
        self.repo
            .upsert_mapping(tenant_id, provider, resource_type, external_id, local_id)
            .await
            .map(|_| ())
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

    pub async fn list_mappings(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
    ) -> Result<Vec<TenantExternalMapping>, AppError> {
        self.repo
            .list_mappings(tenant_id, provider, resource_type)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

    pub async fn delete_mapping(
        &self,
        tenant_id: Uuid,
        provider: &str,
        resource_type: &str,
        external_id: &str,
    ) -> Result<(), AppError> {
        self.repo
            .delete_mapping(tenant_id, provider, resource_type, external_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))
    }
}

fn hash_token(raw: &str) -> String {
    hex::encode(Sha256::digest(raw.as_bytes()))
}

fn public_config(row: &TenantIdpConfig) -> serde_json::Value {
    serde_json::json!({
        "provider": row.provider,
        "enabled": row.enabled,
        "config": row.config,
        "has_secret": row.secret_encrypted.is_some(),
        "updated_at": row.updated_at,
    })
}
