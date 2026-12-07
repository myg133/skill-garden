//! One-time agent bootstrap tokens.
//!
//! The user creates an API key manually (that step stays manual by design); the
//! plaintext key is only visible at creation time. We encrypt it into a
//! single-use token so the agent can fetch the key without the long-lived
//! secret ever appearing in a chat transcript.
//!
//! Tokens expire by USE only — no TTL. The first successful redemption wins.

use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::error::AppError;
use crate::utils::secrets;

#[derive(Clone)]
pub struct AgentSetupService {
    pool: PgPool,
    key: [u8; 32],
}

pub enum RedeemError {
    /// Token hash is unknown — wrong token or never issued by this server.
    NotFound,
    /// Token was already redeemed once. Tokens are single-use by design.
    AlreadyUsed,
    Internal(String),
}

impl AgentSetupService {
    pub fn new(pool: PgPool) -> Self {
        let key = secrets::load_key().unwrap_or_else(|e| {
            tracing::warn!("Agent setup token encryption key unavailable: {}", e);
            [0u8; 32]
        });
        Self { pool, key }
    }

    /// Issue a one-time token bound to `identity_id` that redeems to `api_key`.
    /// Returns the raw token (shown to the user exactly once).
    pub async fn issue(
        &self,
        identity_id: Uuid,
        tenant_id: Option<Uuid>,
        api_key: &str,
    ) -> Result<String, AppError> {
        let raw = format!("ot_{}", Uuid::new_v4().simple());
        let hash = hash_token(&raw);
        let prefix: String = raw.chars().take(11).collect();
        let ciphertext = secrets::encrypt(api_key, &self.key)
            .map_err(|e| AppError::InternalError(format!("encrypt api key: {e}")))?;

        sqlx::query(
            r#"
            INSERT INTO agent_setup_tokens
                (token_hash, token_prefix, api_key_ciphertext, identity_id, tenant_id)
            VALUES ($1, $2, $3, $4, $5)
            "#,
        )
        .bind(&hash)
        .bind(&prefix)
        .bind(&ciphertext)
        .bind(identity_id)
        .bind(tenant_id)
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::InternalError(e.to_string()))?;

        Ok(raw)
    }

    /// Redeem a token exactly once. The UPDATE ... RETURNING is what makes
    /// this atomic: concurrent redemptions race on `used_at IS NULL` and only
    /// the winner gets the ciphertext back.
    pub async fn redeem(
        &self,
        raw_token: &str,
        ip: Option<&str>,
        user_agent: Option<&str>,
    ) -> Result<String, RedeemError> {
        let hash = hash_token(raw_token);

        let row: Option<(String,)> = sqlx::query_as(
            r#"
            UPDATE agent_setup_tokens
               SET used_at = NOW(), used_ip = $2, used_user_agent = $3
             WHERE token_hash = $1 AND used_at IS NULL
            RETURNING api_key_ciphertext
            "#,
        )
        .bind(&hash)
        .bind(ip)
        .bind(user_agent)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| RedeemError::Internal(e.to_string()))?;

        match row {
            Some((ciphertext,)) => secrets::decrypt(&ciphertext, &self.key)
                .map_err(|e| RedeemError::Internal(format!("decrypt api key: {e}"))),
            None => {
                // Distinguish "never existed" from "already used" for a clearer
                // instruction to the agent.
                let used: Option<(Option<chrono::DateTime<chrono::Utc>>,)> =
                    sqlx::query_as("SELECT used_at FROM agent_setup_tokens WHERE token_hash = $1")
                        .bind(&hash)
                        .fetch_optional(&self.pool)
                        .await
                        .map_err(|e| RedeemError::Internal(e.to_string()))?;
                match used {
                    Some(_) => Err(RedeemError::AlreadyUsed),
                    None => Err(RedeemError::NotFound),
                }
            }
        }
    }
}

fn hash_token(raw: &str) -> String {
    hex::encode(Sha256::digest(raw.as_bytes()))
}
