//! Public profile and private profile update handlers.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use raskol_protocol::{SelfUser, UpdateProfileRequest, UserProfile};
use raskol_store::repositories::users as user_repo;
use uuid::Uuid;

use crate::auth::{authenticated, to_self_user};
use crate::{ApiError, AppState, app_db, map_store_error};

/// Updates the caller's profile fields.
#[utoipa::path(
    patch,
    path = "/v1/users/@me",
    tag = "users",
    security(("bearer_auth" = [])),
    request_body = UpdateProfileRequest,
    responses(
        (status = 200, description = "Updated account", body = SelfUser),
        (status = 400, description = "Invalid input", body = raskol_protocol::ProblemDetails),
        (status = 401, description = "Missing or invalid token", body = raskol_protocol::ProblemDetails)
    )
)]
pub async fn patch_me(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<UpdateProfileRequest>,
) -> Result<Json<SelfUser>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    validate_profile_update(&request, &trace)?;

    let db = app_db(&state, &trace)?;
    let tx = raskol_store::transaction_for_user(db, claims.sub, &trace)
        .await
        .map_err(|err| map_store_error(err, &trace))?;

    user_repo::update_profile(
        &tx,
        claims.sub,
        user_repo::ProfileUpdate {
            display_name: request.display_name.as_deref(),
            bio: request.bio.as_deref(),
            avatar_url: request.avatar_url.as_deref(),
            banner_url: request.banner_url.as_deref(),
        },
    )
    .await
    .map_err(|err| map_store_error(err, &trace))?;

    tx.commit()
        .await
        .map_err(|err| map_store_error(raskol_store::StoreError::Db(err), &trace))?;

    let auth = state
        .auth
        .as_ref()
        .ok_or_else(|| ApiError::service_unavailable("auth is not configured", &trace))?;
    let (user, verified, mfa_enabled) = auth
        .self_user(claims.sub)
        .await
        .map_err(|err| map_auth(err, &trace))?;

    Ok(Json(to_self_user(&user, verified, mfa_enabled)))
}

/// Returns the public profile of another user.
#[utoipa::path(
    get,
    path = "/v1/users/{id}",
    tag = "users",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "User UUID")),
    responses(
        (status = 200, description = "Public profile", body = UserProfile),
        (status = 404, description = "User not found", body = raskol_protocol::ProblemDetails)
    )
)]
pub async fn get_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(raw_id): Path<String>,
) -> Result<Json<UserProfile>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;
    let user_id =
        Uuid::parse_str(&raw_id).map_err(|_| ApiError::invalid_input("invalid user id", &trace))?;

    let db = app_db(&state, &trace)?;
    let tx = raskol_store::transaction_for_user(db, claims.sub, &trace)
        .await
        .map_err(|err| map_store_error(err, &trace))?;

    let user = user_repo::find_public_user(&tx, user_id)
        .await
        .map_err(|err| map_store_error(err, &trace))?
        .ok_or_else(|| ApiError::not_found("user not found", &trace))?;

    tx.commit()
        .await
        .map_err(|err| map_store_error(raskol_store::StoreError::Db(err), &trace))?;

    Ok(Json(to_profile(&user)))
}

fn to_profile(user: &user_repo::PublicUser) -> UserProfile {
    UserProfile {
        id: user.id,
        handle: user.handle.clone(),
        display_name: user.display_name.clone(),
        bio: user.bio.clone(),
        avatar_url: user.avatar_url.clone(),
        banner_url: user.banner_url.clone(),
        is_guest: user.is_guest,
    }
}

fn validate_profile_update(request: &UpdateProfileRequest, trace: &str) -> Result<(), ApiError> {
    if let Some(name) = &request.display_name {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 64 {
            return Err(ApiError::invalid_input("invalid display_name", trace));
        }
    }
    if let Some(bio) = &request.bio
        && bio.chars().count() > 500
    {
        return Err(ApiError::invalid_input("bio is too long", trace));
    }
    for url in [&request.avatar_url, &request.banner_url] {
        if let Some(url) = url
            && !is_http_url(url)
        {
            return Err(ApiError::invalid_input("invalid asset url", trace));
        }
    }
    Ok(())
}

fn is_http_url(value: &str) -> bool {
    value.len() <= 2048
        && (value.starts_with("https://") || value.starts_with("http://"))
        && !value.chars().any(char::is_whitespace)
}

fn map_auth(error: raskol_auth::AuthError, trace: &str) -> ApiError {
    match error {
        raskol_auth::AuthError::InvalidToken | raskol_auth::AuthError::ExpiredToken => {
            ApiError::unauthorized("invalid or expired token", trace)
        }
        _ => {
            tracing::error!(trace_id = trace, "profile auth failure");
            ApiError::internal(trace)
        }
    }
}
