//! Typed configuration loading and startup validation for Drocsid.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;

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
    pub observability: ObservabilityConfig,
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
                region: "sa-east-1".to_owned(),
            },
            database: DatabaseConfig {
                app_url: None,
                auth_url: None,
                migrator_url: None,
                max_connections: 16,
            },
            redis: RedisConfig { url: None },
            observability: ObservabilityConfig {
                log_level: "info,drocsid=debug".to_owned(),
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

        Ok(())
    }

    fn apply_env_overrides(&mut self) -> Result<(), ConfigError> {
        if let Some(val) = non_empty_env("DROCSID_ENV") {
            self.env = match val.to_ascii_lowercase().as_str() {
                "development" | "dev" => Environment::Development,
                "staging" => Environment::Staging,
                "production" | "prod" => Environment::Production,
                other => {
                    return Err(ConfigError::Validation(format!(
                        "invalid DROCSID_ENV value '{other}'; expected development, staging, or production"
                    )));
                }
            };
        }

        if let Some(val) = non_empty_env("DROCSID_SERVER_HOST") {
            self.server.host = val.parse().map_err(|_| {
                ConfigError::Validation(format!("invalid DROCSID_SERVER_HOST IP '{val}'"))
            })?;
        }

        if let Some(val) = non_empty_env("DROCSID_SERVER_PORT") {
            self.server.port = val.parse().map_err(|_| {
                ConfigError::Validation(format!("invalid DROCSID_SERVER_PORT '{val}'"))
            })?;
        }

        if let Some(val) = non_empty_env("DROCSID_PUBLIC_IP") {
            self.server.public_ip = val.parse().map_err(|_| {
                ConfigError::Validation(format!("invalid DROCSID_PUBLIC_IP '{val}'"))
            })?;
        }

        if let Some(val) = non_empty_env("DROCSID_REGION") {
            self.server.region = val;
        }

        if let Some(val) = non_empty_env("DROCSID_APP_DATABASE_URL") {
            self.database.app_url = Some(val);
        }
        if let Some(val) = non_empty_env("DROCSID_AUTH_DATABASE_URL") {
            self.database.auth_url = Some(val);
        }
        if let Some(val) = non_empty_env("DATABASE_URL") {
            self.database.migrator_url = Some(val);
        }
        if let Some(val) = non_empty_env("REDIS_URL") {
            self.redis.url = Some(val);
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

fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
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

        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn invalid_database_url_fails_validation() {
        let mut cfg = AppConfig::default();
        cfg.database.app_url = Some("not-a-valid-url".to_owned());

        let err = cfg.validate().expect_err("invalid url must fail");
        assert!(err.to_string().contains("database.app_url"));
    }
}
