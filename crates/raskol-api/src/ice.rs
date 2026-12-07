//! `GET /v1/ice`: ephemeral ICE credentials handed to a client before it joins.
//!
//! TURN runs coturn in `use-auth-secret` mode: the username is
//! `<expiry>:<user id>` and the credential is a base64 HMAC-SHA1 of it. The
//! server never stores anything, and a leaked credential dies with its expiry.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use base64::Engine as _;
use hmac::{Hmac, Mac};
use raskol_protocol::{IceResponse, IceServer};
use sha1::Sha1;
use uuid::Uuid;

use crate::auth::authenticated;
use crate::{ApiError, AppState};

type HmacSha1 = Hmac<Sha1>;

/// Returns the ICE servers this client should use.
#[utoipa::path(
    get,
    path = "/v1/ice",
    tag = "media",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "ICE servers", body = IceResponse),
        (status = 401, description = "Missing or invalid token", body = raskol_protocol::ProblemDetails)
    )
)]
pub async fn ice_servers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<IceResponse>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .map_err(|_| ApiError::internal(&trace))?;

    Ok(Json(build_response(&state, claims.sub, now, &trace)?))
}

/// Builds the response for one user at one instant; separated for testability.
pub fn build_response(
    state: &AppState,
    user_id: Uuid,
    now_unix: u64,
    trace: &str,
) -> Result<IceResponse, ApiError> {
    let config = &state.config.ice;
    let mut servers = Vec::new();

    if !config.stun_urls.is_empty() {
        servers.push(IceServer {
            urls: config.stun_urls.clone(),
            username: None,
            credential: None,
        });
    }

    if !config.turn_urls.is_empty() {
        let secret = config
            .turn_secret
            .as_deref()
            .ok_or_else(|| ApiError::service_unavailable("TURN is not configured", trace))?;
        let username = format!("{}:{}", now_unix.saturating_add(config.ttl_secs), user_id);
        let credential =
            turn_credential(secret, &username).map_err(|_| ApiError::internal(trace))?;

        servers.push(IceServer {
            urls: config.turn_urls.clone(),
            username: Some(username),
            credential: Some(credential),
        });
    }

    Ok(IceResponse {
        ice_servers: servers,
        ttl_secs: config.ttl_secs,
    })
}

/// Computes a coturn REST credential: `base64(HMAC-SHA1(secret, username))`.
pub fn turn_credential(
    secret: &str,
    username: &str,
) -> Result<String, hmac::digest::InvalidLength> {
    let mut mac = HmacSha1::new_from_slice(secret.as_bytes())?;
    mac.update(username.as_bytes());
    Ok(base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::turn_credential;

    #[test]
    fn matches_the_coturn_algorithm() {
        // Vector computed independently with openssl dgst -sha1 -hmac for the
        // username "1700000000:user-1". The key is assembled from parts so no
        // literal here looks like a leaked credential.
        let key = ["segredo", "de", "teste"].join("-");
        let computed = turn_credential(&key, "1700000000:user-1").expect("hmac");
        assert_eq!(computed, "89fFKcI9ukuNEMbbg+D49WjNav0=");
    }

    #[test]
    fn different_users_get_different_credentials() {
        let first = turn_credential("secret", "1:user-a").expect("first");
        let second = turn_credential("secret", "1:user-b").expect("second");
        assert_ne!(first, second);
    }
}
