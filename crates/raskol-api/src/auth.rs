//! Auth, registration, guest, and private-profile HTTP handlers.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use raskol_auth::{AccessClaims, AuthError, AuthService, LoginOutcome, RegisterInput};
use raskol_obs::TRACE_ID_HEADER;
use raskol_protocol::{
    AuthSession, ErrorCode, GuestRequest, LoginRequest, LoginResponse, LogoutRequest,
    PasswordResetConfirmRequest, PasswordResetRequest, ProblemDetails, RefreshRequest,
    RegisterRequest, RegisterResponse, ResendVerificationRequest, SelfUser, TokenPair,
    VerifyEmailRequest,
};
use raskol_store::entities::users;

use crate::{ApiError, AppState, rate_limit};

/// Creates an account. Requires e-mail verification later, but issues no tokens yet.
#[utoipa::path(
    post,
    path = "/v1/auth/register",
    tag = "auth",
    request_body = RegisterRequest,
    responses(
        (status = 201, description = "Account created", body = RegisterResponse),
        (status = 400, description = "Invalid input", body = ProblemDetails),
        (status = 409, description = "Handle or e-mail already in use", body = ProblemDetails),
        (status = 429, description = "Rate limited", body = ProblemDetails)
    )
)]
pub async fn register(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(request): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<RegisterResponse>), ApiError> {
    let trace = trace_id(&headers);
    let client = rate_limit::client_ip(&headers, peer);
    rate_limit::check(
        &state,
        rate_limit::REGISTER_PER_IP,
        &client.to_string(),
        &trace,
    )
    .await?;
    let auth = auth_service(&state, &trace)?;

    let user = match auth
        .register(RegisterInput {
            email: &request.email,
            handle: &request.handle,
            password: &request.password,
            display_name: &request.display_name,
        })
        .await
    {
        Ok(user) => {
            metrics::counter!("raskol_auth_register_total", "outcome" => "ok").increment(1);
            user
        }
        Err(err) => {
            let label = match &err {
                AuthError::Conflict(_) => "conflict",
                AuthError::InvalidInput(_) => "invalid_input",
                _ => "error",
            };
            metrics::counter!("raskol_auth_register_total", "outcome" => label).increment(1);
            return Err(map_auth_error(err, &trace));
        }
    };

    Ok((
        StatusCode::CREATED,
        Json(RegisterResponse {
            user: to_self_user(&user, false, false),
        }),
    ))
}

/// Verifies a password and returns an access/refresh pair.
#[utoipa::path(
    post,
    path = "/v1/auth/login",
    tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Session or MFA challenge", body = LoginResponse),
        (status = 400, description = "Invalid input", body = ProblemDetails),
        (status = 401, description = "Invalid credentials", body = ProblemDetails),
        (status = 429, description = "Rate limited", body = ProblemDetails)
    )
)]
pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(request): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    let trace = trace_id(&headers);
    let client = rate_limit::client_ip(&headers, peer);
    rate_limit::check(
        &state,
        rate_limit::LOGIN_PER_IP,
        &client.to_string(),
        &trace,
    )
    .await?;
    rate_limit::check(
        &state,
        rate_limit::LOGIN_PER_ACCOUNT,
        &request.email,
        &trace,
    )
    .await?;
    let auth = auth_service(&state, &trace)?;

    let outcome = match auth.login(&request.email, &request.password).await {
        Ok(outcome) => {
            let label = match &outcome {
                LoginOutcome::Session(_) => "ok",
                LoginOutcome::MfaRequired { .. } => "mfa_required",
            };
            metrics::counter!("raskol_auth_login_total", "outcome" => label).increment(1);
            outcome
        }
        Err(err) => {
            let label = match &err {
                AuthError::InvalidCredentials => "invalid_credentials",
                AuthError::InvalidInput(_) => "invalid_input",
                _ => "error",
            };
            metrics::counter!("raskol_auth_login_total", "outcome" => label).increment(1);
            return Err(map_auth_error(err, &trace));
        }
    };

    match outcome {
        LoginOutcome::Session(session) => {
            let session = *session;
            Ok(Json(LoginResponse::Ok {
                session: AuthSession {
                    access_token: session.access_token,
                    refresh_token: session.refresh_token,
                    user: to_self_user(&session.user, session.email_verified, false),
                },
            }))
        }
        LoginOutcome::MfaRequired {
            challenge_token,
            expires_in,
        } => Ok(Json(LoginResponse::MfaRequired {
            challenge_token,
            expires_in,
        })),
    }
}

/// Creates a room-scoped guest session.
#[utoipa::path(
    post,
    path = "/v1/auth/guest",
    tag = "auth",
    request_body = GuestRequest,
    responses(
        (status = 200, description = "Guest session", body = AuthSession),
        (status = 400, description = "Invalid input", body = ProblemDetails)
    )
)]
pub async fn guest(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<GuestRequest>,
) -> Result<Json<AuthSession>, ApiError> {
    let trace = trace_id(&headers);
    let auth = auth_service(&state, &trace)?;

    let session = auth
        .guest(&request.device_id)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(Json(AuthSession {
        access_token: session.access_token,
        refresh_token: session.refresh_token,
        user: to_self_user(&session.user, session.email_verified, false),
    }))
}

/// Rotates the refresh token and issues a new pair.
#[utoipa::path(
    post,
    path = "/v1/auth/refresh",
    tag = "auth",
    request_body = RefreshRequest,
    responses(
        (status = 200, description = "Rotated token pair", body = TokenPair),
        (status = 401, description = "Invalid, expired, or reused token", body = ProblemDetails)
    )
)]
pub async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RefreshRequest>,
) -> Result<Json<TokenPair>, ApiError> {
    let trace = trace_id(&headers);
    let auth = auth_service(&state, &trace)?;

    let tokens = auth
        .refresh(&request.refresh_token)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(Json(TokenPair {
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
    }))
}

/// Revokes the refresh-token family. Always returns 204 to avoid token enumeration.
#[utoipa::path(
    post,
    path = "/v1/auth/logout",
    tag = "auth",
    request_body = LogoutRequest,
    responses((status = 204, description = "Session revoked"))
)]
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<LogoutRequest>,
) -> Result<StatusCode, ApiError> {
    let trace = trace_id(&headers);
    let auth = auth_service(&state, &trace)?;

    auth.logout(bearer_token(&headers), &request.refresh_token)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(StatusCode::NO_CONTENT)
}

/// Returns the private account view for the access token.
#[utoipa::path(
    get,
    path = "/v1/users/@me",
    tag = "auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Current account", body = SelfUser),
        (status = 401, description = "Missing or invalid token", body = ProblemDetails)
    )
)]
pub async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SelfUser>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    let auth = auth_service(&state, &trace)?;
    let (user, email_verified, mfa_enabled) = auth
        .self_user(claims.sub)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(Json(to_self_user(&user, email_verified, mfa_enabled)))
}

/// Confirms an e-mail address using the token from the link.
#[utoipa::path(
    post,
    path = "/v1/auth/verify-email",
    tag = "auth",
    request_body = VerifyEmailRequest,
    responses(
        (status = 204, description = "E-mail verified"),
        (status = 401, description = "Invalid or expired token", body = ProblemDetails)
    )
)]
pub async fn verify_email(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<VerifyEmailRequest>,
) -> Result<StatusCode, ApiError> {
    let trace = trace_id(&headers);
    let auth = auth_service(&state, &trace)?;

    auth.verify_email(&request.token)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(StatusCode::NO_CONTENT)
}

/// Sends another verification link. Always 204, so the endpoint cannot be used
/// to discover whether an address has an account.
#[utoipa::path(
    post,
    path = "/v1/auth/verify-email/request",
    tag = "auth",
    request_body = ResendVerificationRequest,
    responses(
        (status = 204, description = "Request accepted"),
        (status = 429, description = "Rate limited", body = ProblemDetails)
    )
)]
pub async fn request_verification(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ResendVerificationRequest>,
) -> Result<StatusCode, ApiError> {
    let trace = trace_id(&headers);
    rate_limit::check(
        &state,
        rate_limit::VERIFY_RESEND_PER_EMAIL,
        &request.email,
        &trace,
    )
    .await?;

    let auth = auth_service(&state, &trace)?;
    auth.request_email_verification_for(&request.email)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(StatusCode::NO_CONTENT)
}

/// Requests a password-reset link. Always 204, so it cannot be used to discover
/// which addresses have accounts.
#[utoipa::path(
    post,
    path = "/v1/auth/password-reset",
    tag = "auth",
    request_body = PasswordResetRequest,
    responses(
        (status = 204, description = "Request accepted"),
        (status = 429, description = "Rate limited", body = ProblemDetails)
    )
)]
pub async fn request_password_reset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<PasswordResetRequest>,
) -> Result<StatusCode, ApiError> {
    let trace = trace_id(&headers);
    rate_limit::check(
        &state,
        rate_limit::PASSWORD_RESET_PER_EMAIL,
        &request.email,
        &trace,
    )
    .await?;

    let auth = auth_service(&state, &trace)?;
    auth.request_password_reset(&request.email)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(StatusCode::NO_CONTENT)
}

/// Consumes a reset token, replaces the password and ends every session.
#[utoipa::path(
    post,
    path = "/v1/auth/password-reset/confirm",
    tag = "auth",
    request_body = PasswordResetConfirmRequest,
    responses(
        (status = 204, description = "Password changed"),
        (status = 400, description = "Invalid input", body = ProblemDetails),
        (status = 401, description = "Invalid or expired token", body = ProblemDetails)
    )
)]
pub async fn confirm_password_reset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<PasswordResetConfirmRequest>,
) -> Result<StatusCode, ApiError> {
    let trace = trace_id(&headers);
    let auth = auth_service(&state, &trace)?;

    auth.confirm_password_reset(&request.token, &request.password)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;

    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn auth_service<'a>(
    state: &'a AppState,
    trace: &str,
) -> Result<&'a Arc<AuthService>, ApiError> {
    state
        .auth
        .as_ref()
        .ok_or_else(|| ApiError::service_unavailable("auth is not configured", trace))
}

/// Extracts and verifies the bearer token, returning claims and the trace id.
pub(crate) async fn authenticated(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(AccessClaims, String), ApiError> {
    let trace = trace_id(headers);
    let auth = auth_service(state, &trace)?;
    let token = bearer_token(headers)
        .ok_or_else(|| ApiError::unauthorized("missing bearer token", &trace))?;
    let claims = auth
        .verify_access(token)
        .await
        .map_err(|err| map_auth_error(err, &trace))?;
    Ok((claims, trace))
}

pub(crate) fn trace_id(headers: &HeaderMap) -> String {
    headers
        .get(&TRACE_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown")
        .to_owned()
}

pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() {
        return None;
    }
    Some(token)
}

pub(crate) fn to_self_user(
    user: &users::Model,
    email_verified: bool,
    mfa_enabled: bool,
) -> SelfUser {
    SelfUser {
        id: user.id,
        handle: user.handle.clone(),
        display_name: user.display_name.clone(),
        bio: user.bio.clone(),
        avatar_url: user.avatar_url.clone(),
        banner_url: user.banner_url.clone(),
        is_guest: user.is_guest,
        email: user.email.clone(),
        email_verified,
        mfa_enabled,
    }
}

pub(crate) fn map_auth_error(error: AuthError, trace: &str) -> ApiError {
    match error {
        AuthError::InvalidCredentials => ApiError::invalid_credentials(trace),
        AuthError::InvalidInput(field) => {
            ApiError::invalid_input(format!("invalid {field}"), trace)
        }
        AuthError::Conflict(detail) => ApiError::conflict(detail, trace),
        AuthError::InvalidToken | AuthError::ExpiredToken => {
            ApiError::unauthorized("invalid or expired token", trace)
        }
        AuthError::MfaInvalid => ApiError::new(
            StatusCode::UNAUTHORIZED,
            ErrorCode::MfaInvalid,
            "invalid MFA code",
            trace,
        ),
        AuthError::ChallengeExpired => ApiError::new(
            StatusCode::UNAUTHORIZED,
            ErrorCode::ChallengeExpired,
            "MFA challenge expired",
            trace,
        ),
        AuthError::MfaNotEnabled => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::MfaNotEnabled,
            "MFA is not enabled",
            trace,
        ),
        AuthError::MfaNotConfigured => {
            ApiError::service_unavailable("MFA is not configured", trace)
        }
        _ => {
            tracing::error!(trace_id = trace, "internal auth failure");
            ApiError::internal(trace)
        }
    }
}
