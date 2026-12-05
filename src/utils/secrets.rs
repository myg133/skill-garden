//! Tenant IdP secret encryption.
//! AES-256-GCM; ciphertext format: sgsec_<base64(nonce || ciphertext||tag)>.

use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use sha2::{Digest, Sha256};

const PREFIX: &str = "sgsec_";
const NONCE: usize = 12;

pub fn encrypt(plain: &str, key: &[u8; 32]) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let mut nonce_bytes = [0u8; NONCE];
    OsRng.fill_bytes(&mut nonce_bytes);
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(NONCE + ciphertext.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(format!("{}{}", PREFIX, BASE64.encode(out)))
}

pub fn decrypt(value: &str, key: &[u8; 32]) -> Result<String, String> {
    let encoded = value
        .strip_prefix(PREFIX)
        .ok_or_else(|| "invalid secret format".to_string())?;
    let bytes = BASE64.decode(encoded).map_err(|e| e.to_string())?;
    if bytes.len() <= NONCE {
        return Err("secret is truncated".to_string());
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let plain = cipher
        .decrypt(Nonce::from_slice(&bytes[..NONCE]), &bytes[NONCE..])
        .map_err(|e| e.to_string())?;
    String::from_utf8(plain).map_err(|e| e.to_string())
}

/// Prefer a dedicated 32-byte hex key. For local/dev, derive from JWT secret.
pub fn load_key() -> Result<[u8; 32], String> {
    for var in ["SKILLGARDEN_SECRETS_KEY", "SKILLGARDEN_CLI_ENCRYPTION_KEY"] {
        if let Ok(hex_str) = std::env::var(var) {
            let bytes = hex::decode(hex_str).map_err(|e| format!("{var}: {e}"))?;
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(key);
            }
        }
    }
    if let Ok(secret) = std::env::var("SKILLGARDEN_JWT_SECRET") {
        if !secret.is_empty() {
            return Ok(Sha256::digest(secret.as_bytes()).into());
        }
    }
    Err("SKILLGARDEN_SECRETS_KEY or SKILLGARDEN_JWT_SECRET is required".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let key = [7u8; 32];
        let enc = encrypt("client-secret", &key).unwrap();
        assert!(enc.starts_with(PREFIX));
        assert_eq!(decrypt(&enc, &key).unwrap(), "client-secret");
    }

    #[test]
    fn wrong_key_fails() {
        let enc = encrypt("secret", &[1u8; 32]).unwrap();
        assert!(decrypt(&enc, &[2u8; 32]).is_err());
    }
}
