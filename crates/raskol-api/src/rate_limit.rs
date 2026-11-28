//! Redis-backed fixed-window rate limits for authentication endpoints.
//!
//! Limits come from `specs/001-identity/plan.md` (security section): login is
//! `5/min/IP` and `10/h/account`, registration `5/h/IP`. Counters are keyed by a
//! digest of the subject so neither IPs nor e-mails are stored in Redis.
//!
//! A limit is a *ceiling on attempts*, including successful ones: an attacker
//! holding valid credentials must still be throttled.

use std::net::{IpAddr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::http::HeaderMap;
use metrics::counter;
use sha2::{Digest, Sha256};

use crate::{ApiError, AppState};

/// One rule: a named counter, the attempts allowed per window and the window.
#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub scope: &'static str,
    pub max: u64,
    pub window_secs: u64,
}

impl Limit {
    const fn new(scope: &'static str, max: u64, window_secs: u64) -> Self {
        Self {
            scope,
            max,
            window_secs,
        }
    }

    fn retry_after_ms(self) -> u64 {
        self.window_secs * 1000
    }
}

/// Login attempts allowed per client IP: 5/min.
pub const LOGIN_PER_IP: Limit = Limit::new("login_ip", 5, 60);
/// Login attempts allowed per account: 10/h.
pub const LOGIN_PER_ACCOUNT: Limit = Limit::new("login_account", 10, 3600);
/// Password-reset requests allowed per address: 3/h.
pub const PASSWORD_RESET_PER_EMAIL: Limit = Limit::new("password_reset_email", 3, 3600);
/// Verification resends allowed per address: 3/h.
pub const VERIFY_RESEND_PER_EMAIL: Limit = Limit::new("verify_resend_email", 3, 3600);
/// Account creations allowed per client IP: 5/h.
pub const REGISTER_PER_IP: Limit = Limit::new("register_ip", 5, 3600);

/// Resolves the client IP, trusting `X-Forwarded-For` only behind a loopback proxy.
///
/// The API is reached through Caddy on `127.0.0.1`; a direct client must not be
/// able to pick its own bucket by sending a forged header.
pub fn client_ip(headers: &HeaderMap, peer: SocketAddr) -> IpAddr {
    if peer.ip().is_loopback()
        && let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(',').next())
            .and_then(|value| value.trim().parse().ok())
    {
        return ip;
    }

    peer.ip()
}

/// Counts one attempt for `limit`/`subject` and rejects an exhausted window.
///
/// Fails open when Redis is unavailable: a cache outage already degrades
/// sessions, and it must not take authentication down with it.
pub async fn check(
    state: &AppState,
    limit: Limit,
    subject: &str,
    trace: &str,
) -> Result<(), ApiError> {
    let Some(cache) = state.cache.as_ref() else {
        counter!("raskol_rate_limit_unavailable_total", "scope" => limit.scope).increment(1);
        tracing::warn!(
            scope = limit.scope,
            "rate limit skipped: redis is not configured"
        );
        return Ok(());
    };

    let key = format!("rl:{}:{}", limit.scope, digest(subject));
    let attempts = match cache.incr_with_ttl(&key, limit.window_secs).await {
        Ok(attempts) => attempts,
        Err(_) => {
            counter!("raskol_rate_limit_unavailable_total", "scope" => limit.scope).increment(1);
            tracing::error!(scope = limit.scope, "rate limit counter failed");
            return Ok(());
        }
    };

    if attempts > limit.max {
        counter!("raskol_rate_limited_total", "scope" => limit.scope).increment(1);
        tracing::info!(scope = limit.scope, "rate limit exceeded");
        return Err(ApiError::rate_limited(limit.retry_after_ms(), trace));
    }

    Ok(())
}

/// Short, stable digest of a subject (IP or e-mail) used as the counter key.
fn digest(subject: &str) -> String {
    let hash = Sha256::digest(subject.trim().to_ascii_lowercase().as_bytes());
    hash.iter()
        .take(8)
        .fold(String::with_capacity(16), |mut acc, byte| {
            use std::fmt::Write as _;
            let _ = write!(acc, "{byte:02x}");
            acc
        })
}

/// Extracts the peer address injected by `ConnectInfo`.
pub fn peer_addr(connect_info: &ConnectInfo<SocketAddr>) -> SocketAddr {
    connect_info.0
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::net::{Ipv4Addr, SocketAddr};

    use axum::http::HeaderMap;

    use super::{LOGIN_PER_IP, client_ip, digest};

    fn headers_with_forwarded(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", value.parse().expect("header value"));
        headers
    }

    #[test]
    fn forwarded_header_is_trusted_from_a_loopback_proxy() {
        let peer = SocketAddr::from((Ipv4Addr::LOCALHOST, 40000));
        let headers = headers_with_forwarded("203.0.113.7, 127.0.0.1");
        assert_eq!(client_ip(&headers, peer).to_string(), "203.0.113.7");
    }

    #[test]
    fn forwarded_header_is_ignored_from_a_remote_peer() {
        let peer = SocketAddr::from((Ipv4Addr::new(198, 51, 100, 9), 40000));
        let headers = headers_with_forwarded("203.0.113.7");
        assert_eq!(client_ip(&headers, peer).to_string(), "198.51.100.9");
    }

    #[test]
    fn digest_is_stable_and_case_insensitive() {
        assert_eq!(digest(" User@Example.com "), digest("user@example.com"));
        assert_eq!(digest("user@example.com").len(), 16);
    }

    #[test]
    fn login_limit_matches_the_spec() {
        assert_eq!(LOGIN_PER_IP.max, 5);
        assert_eq!(LOGIN_PER_IP.window_secs, 60);
    }
}
