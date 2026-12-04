//! License File Service
//!
//! Reads and validates license files for enterprise private deployment mode.
//!
//! The service is fail-closed: if `SKILLGARDEN_LICENSE_FILE` is set but the file
//! cannot be read or parsed, quota checks return [`LicenseDenied::InvalidConfig`]
//! (HTTP 503) instead of silently allowing writes. When the env var is not set
//! at all, no license is configured and every quota check passes.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// License file structure for enterprise deployments
///
/// Unknown fields are rejected so a typo in a quota name fails closed instead of
/// silently leaving that quota unlimited.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseFile {
    /// Maximum number of tenants allowed (None = unlimited)
    #[serde(default)]
    pub max_tenants: Option<i32>,
    /// Maximum number of users (identities) allowed (None = unlimited)
    #[serde(default)]
    pub max_users: Option<i32>,
    /// Maximum number of organizations allowed (None = unlimited)
    #[serde(default)]
    pub max_organizations: Option<i32>,
    /// Maximum number of skills allowed (None = unlimited)
    #[serde(default)]
    pub max_skills: Option<i32>,
    /// Enabled features list (e.g., ["sso", "audit"])
    #[serde(default)]
    pub features: Vec<String>,
}

/// Kind of resource governed by a license quota
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaKind {
    Tenants,
    Users,
    Organizations,
    Skills,
}

impl QuotaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            QuotaKind::Tenants => "tenants",
            QuotaKind::Users => "users",
            QuotaKind::Organizations => "organizations",
            QuotaKind::Skills => "skills",
        }
    }

    fn limit(self, license: &LicenseFile) -> Option<i32> {
        match self {
            QuotaKind::Tenants => license.max_tenants,
            QuotaKind::Users => license.max_users,
            QuotaKind::Organizations => license.max_organizations,
            QuotaKind::Skills => license.max_skills,
        }
    }
}

impl std::fmt::Display for QuotaKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when a license check denies a write operation
#[derive(Debug, Clone)]
pub enum LicenseDenied {
    /// The license file was configured but could not be loaded or parsed.
    /// Callers should surface this as HTTP 503. The detailed reason is only
    /// logged (see [`LicenseService::new`]); it never reaches API responses.
    InvalidConfig,
    /// The configured quota for `kind` has been reached. HTTP 400.
    Quota {
        kind: QuotaKind,
        max: i32,
        current: i64,
    },
}

impl std::fmt::Display for LicenseDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LicenseDenied::InvalidConfig => write!(f, "license configuration is invalid"),
            LicenseDenied::Quota { kind, max, current } => write!(
                f,
                "License quota exceeded: {} allows at most {}, current count is {}",
                kind, max, current
            ),
        }
    }
}

impl std::error::Error for LicenseDenied {}

/// License service for reading file-based licenses
#[derive(Debug, Clone)]
pub struct LicenseService {
    license: Option<LicenseFile>,
    license_path: Option<PathBuf>,
    /// Configuration error captured when the env var is set but loading failed
    error: Option<String>,
    /// Whether a license source (env var / explicit path) was configured
    configured: bool,
}

impl Default for LicenseService {
    fn default() -> Self {
        Self::new()
    }
}

impl LicenseService {
    /// Create a new license service, reading from SKILLGARDEN_LICENSE_FILE env var if set
    pub fn new() -> Self {
        match std::env::var("SKILLGARDEN_LICENSE_FILE") {
            // An empty value (common in .env files) means "not configured".
            Ok(path) if !path.trim().is_empty() => {
                Self::from_optional_path(Some(PathBuf::from(path)))
            }
            _ => Self::from_optional_path(None),
        }
    }

    /// Create a license service with a specific path (for testing)
    pub fn from_path(path: &PathBuf) -> Self {
        Self::from_optional_path(Some(path.clone()))
    }

    fn from_optional_path(path: Option<PathBuf>) -> Self {
        match path {
            None => Self {
                license: None,
                license_path: None,
                error: None,
                configured: false,
            },
            Some(path) => match Self::load_license_file(&path) {
                Ok(license) => Self {
                    license: Some(license),
                    license_path: Some(path),
                    error: None,
                    configured: true,
                },
                Err(e) => {
                    let message = e.to_string();
                    tracing::error!(
                        "License file configured but failed to load ({}): {}",
                        path.display(),
                        message
                    );
                    Self {
                        license: None,
                        license_path: Some(path),
                        error: Some(message),
                        configured: true,
                    }
                }
            },
        }
    }

    /// Load and parse a license file
    fn load_license_file(path: &PathBuf) -> Result<LicenseFile, LicenseError> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| LicenseError::FileReadError(e.to_string()))?;

        let license: LicenseFile =
            serde_json::from_str(&content).map_err(|e| LicenseError::ParseError(e.to_string()))?;

        tracing::info!(
            "License file loaded: {} (max_tenants: {:?}, max_users: {:?}, max_organizations: {:?}, max_skills: {:?})",
            path.display(),
            license.max_tenants,
            license.max_users,
            license.max_organizations,
            license.max_skills
        );

        Ok(license)
    }

    /// Whether a license source was configured.
    ///
    /// This is true whenever the env var was set, even if the file is missing or
    /// invalid (fail-closed). It is false only when no license was configured.
    pub fn is_configured(&self) -> bool {
        self.configured
    }

    /// Configuration error captured at load time, if any
    pub fn config_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Get the license path if configured
    pub fn license_path(&self) -> Option<&PathBuf> {
        self.license_path.as_ref()
    }

    /// Get max_tenants limit if configured
    pub fn max_tenants(&self) -> Option<i32> {
        self.license.as_ref().and_then(|l| l.max_tenants)
    }

    /// Get max_users limit if configured
    pub fn max_users(&self) -> Option<i32> {
        self.license.as_ref().and_then(|l| l.max_users)
    }

    /// Get max_organizations limit if configured
    pub fn max_organizations(&self) -> Option<i32> {
        self.license.as_ref().and_then(|l| l.max_organizations)
    }

    /// Get max_skills limit if configured
    pub fn max_skills(&self) -> Option<i32> {
        self.license.as_ref().and_then(|l| l.max_skills)
    }

    /// Check if a feature is enabled in the license
    pub fn has_feature(&self, feature: &str) -> bool {
        self.license
            .as_ref()
            .map(|l| l.features.iter().any(|f| f == feature))
            .unwrap_or(false)
    }

    /// Check whether creating one more resource of `kind` is allowed.
    ///
    /// * Not configured: always allowed.
    /// * Configured but invalid: [`LicenseDenied::InvalidConfig`].
    /// * At/over the configured limit: [`LicenseDenied::Quota`].
    pub fn check_quota(&self, kind: QuotaKind, current: i64) -> Result<(), LicenseDenied> {
        if !self.configured {
            return Ok(());
        }
        if self.error.is_some() {
            return Err(LicenseDenied::InvalidConfig);
        }
        let license = self.license.as_ref().ok_or(LicenseDenied::InvalidConfig)?;

        if let Some(max) = kind.limit(license) {
            if current >= max as i64 {
                return Err(LicenseDenied::Quota { kind, max, current });
            }
        }
        Ok(())
    }

    /// Check if tenant creation is allowed under current quota
    pub fn can_create_tenant(&self, current_count: i64) -> Result<(), LicenseDenied> {
        self.check_quota(QuotaKind::Tenants, current_count)
    }

    /// Check if user (identity) creation is allowed under current quota
    pub fn can_create_user(&self, current_count: i64) -> Result<(), LicenseDenied> {
        self.check_quota(QuotaKind::Users, current_count)
    }

    /// Check if organization creation is allowed under current quota
    pub fn can_create_organization(&self, current_count: i64) -> Result<(), LicenseDenied> {
        self.check_quota(QuotaKind::Organizations, current_count)
    }

    /// Check if skill creation is allowed under current quota
    pub fn can_create_skill(&self, current_count: i64) -> Result<(), LicenseDenied> {
        self.check_quota(QuotaKind::Skills, current_count)
    }
}

/// Error types for license operations
#[derive(Debug, Clone)]
pub enum LicenseError {
    FileReadError(String),
    ParseError(String),
}

impl std::fmt::Display for LicenseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LicenseError::FileReadError(msg) => write!(f, "Failed to read license file: {}", msg),
            LicenseError::ParseError(msg) => write!(f, "Failed to parse license file: {}", msg),
        }
    }
}

impl std::error::Error for LicenseError {}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn unconfigured_service() -> LicenseService {
        LicenseService {
            license: None,
            license_path: None,
            error: None,
            configured: false,
        }
    }

    fn write_license(contents: &str) -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let license_path = temp_dir.path().join("license.json");
        std::fs::write(&license_path, contents).unwrap();
        (temp_dir, license_path)
    }

    #[test]
    fn test_load_valid_license() {
        let (_dir, license_path) = write_license(
            r#"{
            "max_tenants": 5,
            "max_users": 50,
            "max_organizations": 20,
            "max_skills": 200,
            "features": ["sso", "audit"]
        }"#,
        );

        let service = LicenseService::from_path(&license_path);

        assert!(service.is_configured());
        assert_eq!(service.max_tenants(), Some(5));
        assert_eq!(service.max_users(), Some(50));
        assert_eq!(service.max_organizations(), Some(20));
        assert_eq!(service.max_skills(), Some(200));
        assert!(service.has_feature("sso"));
        assert!(service.has_feature("audit"));
        assert!(!service.has_feature("unknown"));
    }

    #[test]
    fn test_load_license_without_quotas() {
        let (_dir, license_path) = write_license(
            r#"{
            "features": ["sso"]
        }"#,
        );

        let service = LicenseService::from_path(&license_path);

        assert!(service.is_configured());
        assert_eq!(service.max_tenants(), None);
        assert_eq!(service.max_users(), None);
        assert_eq!(service.max_organizations(), None);
        assert_eq!(service.max_skills(), None);
    }

    #[test]
    fn test_load_empty_license() {
        let (_dir, license_path) = write_license("{}");

        let service = LicenseService::from_path(&license_path);

        assert!(service.is_configured());
        assert_eq!(service.max_tenants(), None);
        assert_eq!(service.max_users(), None);
        assert!(!service.has_feature("anything"));
    }

    #[test]
    fn test_missing_license_file_is_fail_closed() {
        let temp_dir = TempDir::new().unwrap();
        let license_path = temp_dir.path().join("does-not-exist.json");

        let service = LicenseService::from_path(&license_path);

        assert!(service.is_configured());
        assert!(service.config_error().is_some());
        assert!(matches!(
            service.can_create_tenant(0),
            Err(LicenseDenied::InvalidConfig)
        ));
        assert!(matches!(
            service.can_create_skill(0),
            Err(LicenseDenied::InvalidConfig)
        ));
    }

    #[test]
    fn test_invalid_license_json_is_fail_closed() {
        let (_dir, license_path) = write_license("not valid json");

        let service = LicenseService::from_path(&license_path);

        assert!(service.is_configured());
        assert!(service.config_error().is_some());
        assert!(matches!(
            service.can_create_user(0),
            Err(LicenseDenied::InvalidConfig)
        ));
        assert!(matches!(
            service.can_create_organization(0),
            Err(LicenseDenied::InvalidConfig)
        ));
    }

    #[test]
    fn test_unknown_license_field_is_fail_closed() {
        // Typo in a quota name must not silently leave that quota unlimited.
        let (_dir, license_path) = write_license(r#"{"max_user": 5}"#);

        let service = LicenseService::from_path(&license_path);

        assert!(service.is_configured());
        assert!(service.config_error().is_some());
        assert!(matches!(
            service.can_create_user(0),
            Err(LicenseDenied::InvalidConfig)
        ));
    }

    #[test]
    fn test_invalid_config_message_does_not_leak_details() {
        let (_dir, license_path) = write_license(r#"{"max_users": "not-a-number"}"#);

        let service = LicenseService::from_path(&license_path);
        let err = service.can_create_user(0).unwrap_err();

        assert_eq!(err.to_string(), "license configuration is invalid");
        let api_err: crate::api::error::ApiError = err.into();
        assert!(matches!(
            api_err,
            crate::api::error::ApiError::ServiceUnavailable(msg)
                if msg == "license configuration is invalid"
        ));
    }

    #[test]
    fn test_unconfigured_allows_everything() {
        let service = unconfigured_service();

        assert!(!service.is_configured());
        assert!(service.config_error().is_none());
        assert!(service.can_create_tenant(1_000_000).is_ok());
        assert!(service.can_create_user(1_000_000).is_ok());
        assert!(service.can_create_organization(1_000_000).is_ok());
        assert!(service.can_create_skill(1_000_000).is_ok());
    }

    #[test]
    fn test_quota_boundaries_for_each_kind() {
        let (_dir, license_path) = write_license(
            r#"{
            "max_tenants": 5,
            "max_users": 10,
            "max_organizations": 3,
            "max_skills": 7
        }"#,
        );
        let service = LicenseService::from_path(&license_path);

        // Under the limit
        assert!(service.can_create_tenant(4).is_ok());
        assert!(service.can_create_user(9).is_ok());
        assert!(service.can_create_organization(2).is_ok());
        assert!(service.can_create_skill(6).is_ok());

        // Exactly at the limit
        for (result, expected_kind, expected_max) in [
            (service.can_create_tenant(5), QuotaKind::Tenants, 5),
            (service.can_create_user(10), QuotaKind::Users, 10),
            (
                service.can_create_organization(3),
                QuotaKind::Organizations,
                3,
            ),
            (service.can_create_skill(7), QuotaKind::Skills, 7),
        ] {
            match result {
                Err(LicenseDenied::Quota {
                    kind,
                    max,
                    current: _,
                }) => {
                    assert_eq!(kind, expected_kind);
                    assert_eq!(max, expected_max);
                }
                other => panic!(
                    "expected quota denial for {:?}, got {:?}",
                    expected_kind, other
                ),
            }
        }
    }

    #[test]
    fn test_quota_over_limit() {
        let (_dir, license_path) = write_license(r#"{"max_tenants": 5}"#);
        let service = LicenseService::from_path(&license_path);

        match service.can_create_tenant(10) {
            Err(LicenseDenied::Quota { kind, max, current }) => {
                assert_eq!(kind, QuotaKind::Tenants);
                assert_eq!(max, 5);
                assert_eq!(current, 10);
            }
            other => panic!("expected quota denial, got {:?}", other),
        }
    }

    #[test]
    fn test_unlimited_quotas() {
        // No quota fields specified = unlimited
        let (_dir, license_path) = write_license(r#"{"features": ["sso"]}"#);
        let service = LicenseService::from_path(&license_path);

        assert!(service.can_create_tenant(0).is_ok());
        assert!(service.can_create_tenant(1_000_000).is_ok());
        assert!(service.can_create_user(1_000_000).is_ok());
        assert!(service.can_create_organization(1_000_000).is_ok());
        assert!(service.can_create_skill(1_000_000).is_ok());
    }
}
