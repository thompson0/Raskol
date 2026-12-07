//! Typed configuration loading and startup validation for Raskol.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use figment::Figment;
use figment::providers::{Format, Serialized, Toml};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

/// Errors raised when loading or validating configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to parse configuration: {0}")]
    Parse(#[from] Box<figment::Error>),

    #[error("invalid configuration: {0}")]
    Validation(String),
}

/// Deployment environment mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Environment {
    #[default]
    Development,
    Staging,
    Production,
}

/// Top-level server configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    pub env: Environment,
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub redis: RedisConfig,
    pub auth: AuthConfig,
    pub mfa: MfaConfig,
    pub mail: MailConfig,
    pub ice: IceConfig,
    pub observability: ObservabilityConfig,
}

/// ICE/TURN settings handed to clients before they join a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IceConfig {
    /// Lifetime of the ephemeral TURN credential.
    pub ttl_secs: u64,
    pub stun_urls: Vec<String>,
    pub turn_urls: Vec<String>,
    /// Shared secret of coturn's `use-auth-secret` mode.
    pub turn_secret: Option<String>,
}

/// Transactional e-mail settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailConfig {
    /// `smtp://` or `smtps://` URL; empty disables delivery and e-mail endpoints.
    pub smtp_url: Option<String>,
    /// `From` header used on every message.
    pub from: String,
    /// Public base URL used to build the web fallback links.
    pub link_base: String,
}

/// HTTP/WS server binding and network identity configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    pub host: IpAddr,
    pub port: u16,
    pub public_ip: IpAddr,
    pub region: String,
}

/// PostgreSQL connection URLs separated by RLS role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DatabaseConfig {
    pub app_url: Option<String>,
    pub auth_url: Option<String>,
    pub migrator_url: Option<String>,
    pub max_connections: u32,
}

/// Redis connection configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RedisConfig {
    pub url: Option<String>,
}

/// Token issuance configuration. Key material is always read from files outside the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthConfig {
    pub issuer: String,
    pub audience: String,
    pub access_ttl_secs: u64,
    pub refresh_ttl_secs: u64,
    pub jwt_kid: Option<String>,
    pub jwt_private_key_path: Option<PathBuf>,
    pub jwt_public_key_path: Option<PathBuf>,
}

/// Optional TOTP MFA configuration. Secrets are encrypted with the supplied key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MfaConfig {
    /// Base64-encoded 32-byte AES-256-GCM key. Empty disables MFA endpoints.
    pub encryption_key: Option<String>,
    pub key_id: String,
    pub challenge_ttl_secs: u64,
    pub max_attempts: u32,
    pub issuer: String,
}

/// Logging, tracing, and OTLP configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservabilityConfig {
    pub log_level: String,
    pub json_logs: bool,
    pub otlp_endpoint: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            env: Environment::Development,
            server: ServerConfig {
                host: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                port: 8080,
                public_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
                region: "us-east-2".to_owned(),
            },
            database: DatabaseConfig {
                app_url: None,
                auth_url: None,
                migrator_url: None,
                max_connections: 16,
            },
            redis: RedisConfig { url: None },
            auth: AuthConfig {
                issuer: "raskol".to_owned(),
                audience: "api".to_owned(),
                access_ttl_secs: 600,
                refresh_ttl_secs: 2_592_000,
                jwt_kid: None,
                jwt_private_key_path: None,
                jwt_public_key_path: None,
            },
            ice: IceConfig {
                ttl_secs: 600,
                stun_urls: Vec::new(),
                turn_urls: Vec::new(),
                turn_secret: None,
            },
            mail: MailConfig {
                smtp_url: None,
                from: "Raskol <no-reply@raskol.dev>".to_owned(),
                link_base: "http://127.0.0.1:8080".to_owned(),
            },
            mfa: MfaConfig {
                encryption_key: None,
                key_id: "v1".to_owned(),
                challenge_ttl_secs: 300,
                max_attempts: 5,
                issuer: "Raskol".to_owned(),
            },
            observability: ObservabilityConfig {
                log_level: "info,raskol=debug".to_owned(),
                json_logs: true,
                otlp_endpoint: None,
            },
        }
    }
}

impl AppConfig {
    /// Loads configuration from defaults, optional `config/local.toml`, and environment variables,
    /// then validates invariants before returning.
    pub fn load() -> Result<Self, ConfigError> {
        let mut figment = Figment::from(Serialized::defaults(Self::default()));

        let local_toml = Path::new("config/local.toml");
        if local_toml.exists() {
            figment = figment.merge(Toml::file(local_toml));
        }

        let mut cfg: Self = figment.extract().map_err(Box::new)?;
        cfg.apply_env_overrides()?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Returns the socket address to bind the HTTP/WS listener on.
    pub fn bind_addr(&self) -> SocketAddr {
        SocketAddr::new(self.server.host, self.server.port)
    }

    /// Validates cross-field and environment-specific startup invariants.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.server.region.trim().is_empty() {
            return Err(ConfigError::Validation(
                "server.region must not be empty".to_owned(),
            ));
        }

        if self.env == Environment::Production {
            if self.server.public_ip.is_loopback() {
                return Err(ConfigError::Validation(
                    "server.public_ip cannot be a loopback address in production".to_owned(),
                ));
            }
            if self.server.public_ip.is_unspecified() {
                return Err(ConfigError::Validation(
                    "server.public_ip cannot be an unspecified address in production".to_owned(),
                ));
            }
            if self.server.port == 0 {
                return Err(ConfigError::Validation(
                    "server.port must be non-zero in production".to_owned(),
                ));
            }
        }

        if self.database.max_connections == 0 {
            return Err(ConfigError::Validation(
                "database.max_connections must be at least 1".to_owned(),
            ));
        }

        validate_optional_url("database.app_url", self.database.app_url.as_deref())?;
        validate_optional_url("database.auth_url", self.database.auth_url.as_deref())?;
        validate_optional_url(
            "database.migrator_url",
            self.database.migrator_url.as_deref(),
        )?;
        validate_optional_url("redis.url", self.redis.url.as_deref())?;
        validate_optional_url(
            "observability.otlp_endpoint",
            self.observability.otlp_endpoint.as_deref(),
        )?;
        if let Some(url) = self.mail.smtp_url.as_deref() {
            let parsed = Url::parse(url).map_err(|err| {
                ConfigError::Validation(format!("invalid RASKOL_MAIL_SMTP_URL: {err}"))
            })?;
            if !matches!(parsed.scheme(), "smtp" | "smtps") {
                return Err(ConfigError::Validation(
                    "RASKOL_MAIL_SMTP_URL must use smtp:// or smtps://".to_owned(),
                ));
            }
        }
        if self.ice.ttl_secs == 0 {
            return Err(ConfigError::Validation(
                "RASKOL_ICE_TTL_SECS must be greater than zero".to_owned(),
            ));
        }
        if !self.ice.turn_urls.is_empty() && self.ice.turn_secret.is_none() {
            return Err(ConfigError::Validation(
                "TURN_URLS requires TURN_SECRET".to_owned(),
            ));
        }
        Url::parse(&self.mail.link_base).map_err(|err| {
            ConfigError::Validation(format!("invalid RASKOL_MAIL_LINK_BASE: {err}"))
        })?;
        if self.mail.from.trim().is_empty() {
            return Err(ConfigError::Validation(
                "mail.from must not be empty".to_owned(),
            ));
        }

        if self.auth.issuer.trim().is_empty() {
            return Err(ConfigError::Validation(
                "auth.issuer must not be empty".to_owned(),
            ));
        }
        if self.auth.audience.trim().is_empty() {
            return Err(ConfigError::Validation(
                "auth.audience must not be empty".to_owned(),
            ));
        }
        if self.auth.access_ttl_secs == 0 {
            return Err(ConfigError::Validation(
                "auth.access_ttl_secs must be greater than zero".to_owned(),
            ));
        }
        if self.auth.refresh_ttl_secs <= self.auth.access_ttl_secs {
            return Err(ConfigError::Validation(
                "auth.refresh_ttl_secs must be greater than auth.access_ttl_secs".to_owned(),
            ));
        }
        if self.mfa.challenge_ttl_secs == 0 {
            return Err(ConfigError::Validation(
                "mfa.challenge_ttl_secs must be greater than zero".to_owned(),
            ));
        }
        if self.mfa.max_attempts == 0 {
            return Err(ConfigError::Validation(
                "mfa.max_attempts must be greater than zero".to_owned(),
            ));
        }
        if self.mfa.issuer.trim().is_empty() || self.mfa.key_id.trim().is_empty() {
            return Err(ConfigError::Validation(
                "mfa.issuer and mfa.key_id must not be empty".to_owned(),
            ));
        }
        if let Some(key) = &self.mfa.encryption_key {
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(key.trim())
                .map_err(|_| {
                    ConfigError::Validation("mfa.encryption_key must be valid base64".to_owned())
                })?;
            if decoded.len() != 32 {
                return Err(ConfigError::Validation(
                    "mfa.encryption_key must decode to 32 bytes".to_owned(),
                ));
            }
        }
        match (
            &self.auth.jwt_private_key_path,
            &self.auth.jwt_public_key_path,
        ) {
            (Some(_), Some(_)) => {}
            (None, None) if self.env != Environment::Production => {}
            (None, None) => {
                return Err(ConfigError::Validation(
                    "auth.jwt_private_key_path and auth.jwt_public_key_path are required in production"
                        .to_owned(),
                ));
            }
            _ => {
                return Err(ConfigError::Validation(
                    "auth.jwt_private_key_path and auth.jwt_public_key_path must be set together"
                        .to_owned(),
                ));
            }
        }

        Ok(())
    }

    fn apply_env_overrides(&mut self) -> Result<(), ConfigError> {
        if let Some(val) = non_empty_env("RASKOL_ENV") {
            self.env = match val.to_ascii_lowercase().as_str() {
                "development" | "dev" => Environment::Development,
                "staging" => Environment::Staging,
                "production" | "prod" => Environment::Production,
                other => {
                    return Err(ConfigError::Validation(format!(
                        "invalid RASKOL_ENV value '{other}'; expected development, staging, or production"
                    )));
                }
            };
        }

        if let Some(val) = non_empty_env("RASKOL_SERVER_HOST") {
            self.server.host = val.parse().map_err(|_| {
                ConfigError::Validation(format!("invalid RASKOL_SERVER_HOST IP '{val}'"))
            })?;
        }

        if let Some(val) = non_empty_env("RASKOL_SERVER_PORT") {
            self.server.port = val.parse().map_err(|_| {
                ConfigError::Validation(format!("invalid RASKOL_SERVER_PORT '{val}'"))
            })?;
        }

        if let Some(val) = non_empty_env("RASKOL_PUBLIC_IP") {
            self.server.public_ip = val.parse().map_err(|_| {
                ConfigError::Validation(format!("invalid RASKOL_PUBLIC_IP '{val}'"))
            })?;
        }

        if let Some(val) = non_empty_env("RASKOL_REGION") {
            self.server.region = val;
        }

        if let Some(val) = non_empty_env("RASKOL_APP_DATABASE_URL") {
            self.database.app_url = Some(val);
        }
        if let Some(val) = non_empty_env("RASKOL_AUTH_DATABASE_URL") {
            self.database.auth_url = Some(val);
        }
        if let Some(val) = non_empty_env("DATABASE_URL") {
            self.database.migrator_url = Some(val);
        }
        if let Some(val) = non_empty_env("REDIS_URL") {
            self.redis.url = Some(val);
        }
        if let Some(val) = non_empty_env("RASKOL_AUTH_ISSUER") {
            self.auth.issuer = val;
        }
        if let Some(val) = non_empty_env("RASKOL_AUTH_AUDIENCE") {
            self.auth.audience = val;
        }
        if let Some(val) = parse_env_u64("RASKOL_ACCESS_TTL_SECS")? {
            self.auth.access_ttl_secs = val;
        }
        if let Some(val) = parse_env_u64("RASKOL_REFRESH_TTL_SECS")? {
            self.auth.refresh_ttl_secs = val;
        }
        if let Some(val) = non_empty_env("RASKOL_JWT_KID") {
            self.auth.jwt_kid = Some(val);
        }
        if let Some(val) = non_empty_env("RASKOL_JWT_PRIVATE_KEY_PATH") {
            self.auth.jwt_private_key_path = Some(PathBuf::from(val));
        }
        if let Some(val) = non_empty_env("RASKOL_JWT_PUBLIC_KEY_PATH") {
            self.auth.jwt_public_key_path = Some(PathBuf::from(val));
        }
        if let Some(val) = non_empty_env("RASKOL_MFA_ENCRYPTION_KEY") {
            self.mfa.encryption_key = Some(val);
        }
        if let Some(val) = non_empty_env("RASKOL_MFA_KEY_ID") {
            self.mfa.key_id = val;
        }
        if let Some(val) = parse_env_u64("RASKOL_MFA_CHALLENGE_TTL_SECS")? {
            self.mfa.challenge_ttl_secs = val;
        }
        if let Some(val) = parse_env_u32("RASKOL_MFA_MAX_ATTEMPTS")? {
            self.mfa.max_attempts = val;
        }
        if let Some(val) = non_empty_env("RASKOL_MFA_ISSUER") {
            self.mfa.issuer = val;
        }
        if let Some(val) = parse_env_u64("RASKOL_ICE_TTL_SECS")? {
            self.ice.ttl_secs = val;
        }
        if let Some(val) = non_empty_env("STUN_URLS") {
            self.ice.stun_urls = split_urls(&val);
        }
        if let Some(val) = non_empty_env("TURN_URLS") {
            self.ice.turn_urls = split_urls(&val);
        }
        if let Some(val) = non_empty_env("TURN_SECRET") {
            self.ice.turn_secret = Some(val);
        }

        if let Some(val) = non_empty_env("RASKOL_MAIL_SMTP_URL") {
            self.mail.smtp_url = Some(val);
        }
        if let Some(val) = non_empty_env("RASKOL_MAIL_FROM") {
            self.mail.from = val;
        }
        if let Some(val) = non_empty_env("RASKOL_MAIL_LINK_BASE") {
            self.mail.link_base = val;
        }

        if let Some(val) = non_empty_env("RUST_LOG") {
            self.observability.log_level = val;
        }
        if let Some(val) = non_empty_env("OTEL_EXPORTER_OTLP_ENDPOINT") {
            self.observability.otlp_endpoint = Some(val);
        }

        Ok(())
    }
}

fn split_urls(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

fn parse_env_u64(key: &str) -> Result<Option<u64>, ConfigError> {
    let Some(raw) = non_empty_env(key) else {
        return Ok(None);
    };
    raw.parse::<u64>().map(Some).map_err(|_| {
        ConfigError::Validation(format!("{key} must be a non-negative integer, got '{raw}'"))
    })
}

fn parse_env_u32(key: &str) -> Result<Option<u32>, ConfigError> {
    let Some(raw) = non_empty_env(key) else {
        return Ok(None);
    };
    raw.parse::<u32>().map(Some).map_err(|_| {
        ConfigError::Validation(format!("{key} must be a non-negative integer, got '{raw}'"))
    })
}

fn validate_optional_url(field: &str, value: Option<&str>) -> Result<(), ConfigError> {
    if let Some(raw) = value {
        Url::parse(raw)
            .map_err(|err| ConfigError::Validation(format!("invalid URL in {field}: {err}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_development_config_is_valid() {
        let cfg = AppConfig::default();
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn loopback_public_ip_fails_in_production() {
        let mut cfg = AppConfig {
            env: Environment::Production,
            ..Default::default()
        };
        cfg.server.public_ip = IpAddr::V4(Ipv4Addr::LOCALHOST);

        let err = cfg
            .validate()
            .expect_err("loopback must fail in production");
        assert!(err.to_string().contains("loopback"));
    }

    #[test]
    fn unspecified_public_ip_fails_in_production() {
        let mut cfg = AppConfig {
            env: Environment::Production,
            ..Default::default()
        };
        cfg.server.public_ip = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

        let err = cfg
            .validate()
            .expect_err("unspecified IP must fail in production");
        assert!(err.to_string().contains("unspecified"));
    }

    #[test]
    fn valid_routable_ip_passes_in_production() {
        let mut cfg = AppConfig {
            env: Environment::Production,
            ..Default::default()
        };
        cfg.server.public_ip = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10));
        cfg.auth.jwt_private_key_path = Some(PathBuf::from("config/jwt_private.pem"));
        cfg.auth.jwt_public_key_path = Some(PathBuf::from("config/jwt_public.pem"));

        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn invalid_database_url_fails_validation() {
        let mut cfg = AppConfig::default();
        cfg.database.app_url = Some("not-a-valid-url".to_owned());

        let err = cfg.validate().expect_err("invalid url must fail");
        assert!(err.to_string().contains("database.app_url"));
    }

    #[test]
    fn mismatched_jwt_key_paths_fail_validation() {
        let mut cfg = AppConfig::default();
        cfg.auth.jwt_private_key_path = Some(PathBuf::from("config/private.pem"));

        let err = cfg.validate().expect_err("mismatched paths must fail");
        assert!(err.to_string().contains("set together"));
    }

    #[test]
    fn zero_access_ttl_fails_validation() {
        let mut cfg = AppConfig::default();
        cfg.auth.access_ttl_secs = 0;

        let err = cfg.validate().expect_err("zero ttl must fail");
        assert!(err.to_string().contains("access_ttl_secs"));
    }

    #[test]
    fn production_requires_jwt_keys() {
        let mut cfg = AppConfig {
            env: Environment::Production,
            ..Default::default()
        };
        cfg.server.public_ip = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10));

        let err = cfg.validate().expect_err("production must require keys");
        assert!(err.to_string().contains("required in production"));
    }
}
