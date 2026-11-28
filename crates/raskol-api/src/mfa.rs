//! MFA enrollment, verification, disable, and recovery-code handlers.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use raskol_protocol::{
    AuthSession, MfaReauthRequest, MfaVerifyRequest, ProblemDetails, RecoveryCodesResponse,
    TotpConfirmRequest, TotpEnrollResponse,
};

use crate::auth::{auth_service, authenticated, map_auth_error, to_self_user};
use crate::{ApiError, AppState};

/// Starts TOTP enrollment and returns the secret + otpauth URL.
#[utoipa::path(
    post,
    path = "/v1/auth/mfa/totp/enroll",
    tag = "auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Pending TOTP factor", body = TotpEnrollResponse),
        (status = 401, description = "Missing or invalid token", body = ProblemDetails),
        (status = 409, description = "MFA already enabled", body = ProblemDetails)
    )
)]
pub async fn enroll(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<TotpEnrollResponse>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    let auth = auth_service(&state, &trace)?;

    let enrollment = auth
        .enroll_totp(claims.sub)
        .await
        .map_err(|error| map_auth_error(error, &trace))?;

    Ok(Json(TotpEnrollResponse {
        secret: enrollment.secret,
        otpauth_url: enrollment.otpauth_url,
    }))
}

/// Confirms the pending TOTP factor and returns recovery codes once.
#[utoipa::path(
    post,
    path = "/v1/auth/mfa/totp/confirm",
    tag = "auth",
    security(("bearer_auth" = [])),
    request_body = TotpConfirmRequest,
    responses(
        (status = 200, description = "MFA activated", body = RecoveryCodesResponse),
        (status = 400, description = "Invalid code", body = ProblemDetails),
        (status = 401, description = "Missing or invalid token", body = ProblemDetails),
        (status = 409, description = "MFA already enabled", body = ProblemDetails)
    )
)]
pub async fn confirm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<TotpConfirmRequest>,
) -> Result<Json<RecoveryCodesResponse>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    let auth = auth_service(&state, &trace)?;

    let codes = auth
        .confirm_totp(claims.sub, &request.code)
        .await
        .map_err(|error| map_auth_error(error, &trace))?;

    Ok(Json(RecoveryCodesResponse {
        recovery_codes: codes,
    }))
}

/// Verifies a login MFA challenge and returns a session.
#[utoipa::path(
    post,
    path = "/v1/auth/mfa/verify",
    tag = "auth",
    request_body = MfaVerifyRequest,
    responses(
        (status = 200, description = "Authenticated session", body = AuthSession),
        (status = 401, description = "Invalid code or expired challenge", body = ProblemDetails)
    )
)]
pub async fn verify(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MfaVerifyRequest>,
) -> Result<Json<AuthSession>, ApiError> {
    let trace = crate::auth::trace_id(&headers);
    let auth = auth_service(&state, &trace)?;

    let session = auth
        .verify_mfa(&request.challenge_token, &request.code)
        .await
        .map_err(|error| map_auth_error(error, &trace))?;

    Ok(Json(AuthSession {
        access_token: session.access_token,
        refresh_token: session.refresh_token,
        user: to_self_user(&session.user, session.email_verified, true),
    }))
}

/// Disables TOTP and removes recovery codes after re-authentication.
#[utoipa::path(
    post,
    path = "/v1/auth/mfa/disable",
    tag = "auth",
    security(("bearer_auth" = [])),
    request_body = MfaReauthRequest,
    responses(
        (status = 204, description = "MFA disabled"),
        (status = 401, description = "Invalid password or code", body = ProblemDetails),
        (status = 409, description = "MFA not enabled", body = ProblemDetails)
    )
)]
pub async fn disable(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MfaReauthRequest>,
) -> Result<StatusCode, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    let auth = auth_service(&state, &trace)?;

    auth.disable_mfa(claims.sub, &request.password, &request.code)
        .await
        .map_err(|error| map_auth_error(error, &trace))?;

    Ok(StatusCode::NO_CONTENT)
}

/// Regenerates recovery codes after re-authentication.
#[utoipa::path(
    post,
    path = "/v1/auth/mfa/recovery-codes",
    tag = "auth",
    security(("bearer_auth" = [])),
    request_body = MfaReauthRequest,
    responses(
        (status = 200, description = "New recovery codes", body = RecoveryCodesResponse),
        (status = 401, description = "Invalid password or code", body = ProblemDetails),
        (status = 409, description = "MFA not enabled", body = ProblemDetails)
    )
)]
pub async fn recovery_codes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MfaReauthRequest>,
) -> Result<Json<RecoveryCodesResponse>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    let auth = auth_service(&state, &trace)?;

    let codes = auth
        .regenerate_recovery_codes(claims.sub, &request.password, &request.code)
        .await
        .map_err(|error| map_auth_error(error, &trace))?;

    Ok(Json(RecoveryCodesResponse {
        recovery_codes: codes,
    }))
}
