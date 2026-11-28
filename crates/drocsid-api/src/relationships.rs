//! Friend-request, block, and relationship-list handlers.

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use drocsid_protocol::{
    RelationshipAction, RelationshipList, RelationshipUpdateRequest, UserSummary,
};
use drocsid_store::repositories::{
    RelationshipKind, relationships as relationship_repo, users as user_repo,
};
use uuid::Uuid;

use crate::auth::authenticated;
use crate::{ApiError, AppState, app_db, map_store_error};

/// Lists friends, incoming/outgoing requests, and blocked users.
#[utoipa::path(
    get,
    path = "/v1/relationships",
    tag = "relationships",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Grouped relationships", body = RelationshipList),
        (status = 401, description = "Missing or invalid token", body = drocsid_protocol::ProblemDetails)
    )
)]
pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RelationshipList>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers)?;
    let db = app_db(&state, &trace)?;
    let tx = drocsid_store::transaction_for_user(db, claims.sub, &trace)
        .await
        .map_err(|err| map_store_error(err, &trace))?;

    let rows = relationship_repo::list_for_user(&tx, claims.sub)
        .await
        .map_err(|err| map_store_error(err, &trace))?;

    let mut friends = Vec::new();
    let mut incoming = Vec::new();
    let mut outgoing = Vec::new();
    let mut blocked = Vec::new();

    for row in &rows {
        let (peer, bucket) = match (row.user_id == claims.sub, row.kind.as_str()) {
            (true, "friend") => (row.target_id, &mut friends),
            (true, "request_out") => (row.target_id, &mut outgoing),
            (false, "request_out") => (row.user_id, &mut incoming),
            (true, "blocked") => (row.target_id, &mut blocked),
            _ => continue,
        };
        bucket.push(peer);
    }

    let ids: Vec<Uuid> = friends
        .iter()
        .chain(incoming.iter())
        .chain(outgoing.iter())
        .chain(blocked.iter())
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let summaries = user_repo::find_summaries(&tx, &ids)
        .await
        .map_err(|err| map_store_error(err, &trace))?;
    let by_id: HashMap<Uuid, UserSummary> = summaries
        .into_iter()
        .map(|user| {
            (
                user.id,
                UserSummary {
                    id: user.id,
                    handle: user.handle,
                    display_name: user.display_name,
                    avatar_url: user.avatar_url,
                    is_guest: user.is_guest,
                },
            )
        })
        .collect();

    tx.commit()
        .await
        .map_err(|err| map_store_error(drocsid_store::StoreError::Db(err), &trace))?;

    let resolve = |ids: Vec<Uuid>| -> Vec<UserSummary> {
        ids.into_iter()
            .filter_map(|id| by_id.get(&id).cloned())
            .collect()
    };

    Ok(Json(RelationshipList {
        friends: resolve(friends),
        incoming: resolve(incoming),
        outgoing: resolve(outgoing),
        blocked: resolve(blocked),
    }))
}

/// Sends a friend request, accepts an incoming request, or blocks a user.
///
/// `friend` creates a request when none exists, accepts an incoming request, and is idempotent
/// otherwise. `blocked` removes both directions and stores an asymmetric block.
#[utoipa::path(
    put,
    path = "/v1/relationships/{user_id}",
    tag = "relationships",
    security(("bearer_auth" = [])),
    params(("user_id" = String, Path, description = "Target user UUID")),
    request_body = RelationshipUpdateRequest,
    responses(
        (status = 204, description = "Relationship updated"),
        (status = 400, description = "Invalid input", body = drocsid_protocol::ProblemDetails),
        (status = 403, description = "Blocked by the target", body = drocsid_protocol::ProblemDetails),
        (status = 409, description = "State conflict", body = drocsid_protocol::ProblemDetails)
    )
)]
pub async fn upsert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(raw_id): Path<String>,
    Json(request): Json<RelationshipUpdateRequest>,
) -> Result<StatusCode, ApiError> {
    let (claims, trace) = authenticated(&state, &headers)?;
    let target_id =
        Uuid::parse_str(&raw_id).map_err(|_| ApiError::invalid_input("invalid user id", &trace))?;
    if target_id == claims.sub {
        return Err(ApiError::invalid_input(
            "cannot create a relationship with yourself",
            &trace,
        ));
    }

    let db = app_db(&state, &trace)?;
    let tx = drocsid_store::transaction_for_user(db, claims.sub, &trace)
        .await
        .map_err(|err| map_store_error(err, &trace))?;

    if relationship_repo::is_blocked_by(&tx, target_id)
        .await
        .map_err(|err| map_store_error(err, &trace))?
    {
        return Err(ApiError::forbidden("the target user blocked you", &trace));
    }

    match request.kind {
        RelationshipAction::Friend => {
            let own = relationship_repo::find(&tx, claims.sub, target_id)
                .await
                .map_err(|err| map_store_error(err, &trace))?;
            let own_kind = own
                .as_ref()
                .map(relationship_repo::kind_of)
                .transpose()
                .map_err(|err| map_store_error(err, &trace))?;

            if own_kind == Some(RelationshipKind::Blocked) {
                return Err(ApiError::conflict(
                    "unblock the user before sending a request",
                    &trace,
                ));
            }

            let incoming = relationship_repo::find(&tx, target_id, claims.sub)
                .await
                .map_err(|err| map_store_error(err, &trace))?;
            let incoming_kind = incoming
                .as_ref()
                .map(relationship_repo::kind_of)
                .transpose()
                .map_err(|err| map_store_error(err, &trace))?;

            if incoming_kind == Some(RelationshipKind::RequestOut)
                || own_kind == Some(RelationshipKind::RequestIn)
            {
                relationship_repo::set_kind(&tx, target_id, claims.sub, RelationshipKind::Friend)
                    .await
                    .map_err(|err| map_store_error(err, &trace))?;
                relationship_repo::upsert(&tx, claims.sub, target_id, RelationshipKind::Friend)
                    .await
                    .map_err(|err| map_store_error(err, &trace))?;
            } else if own_kind != Some(RelationshipKind::Friend)
                && own_kind != Some(RelationshipKind::RequestOut)
            {
                relationship_repo::upsert(&tx, claims.sub, target_id, RelationshipKind::RequestOut)
                    .await
                    .map_err(|err| map_store_error(err, &trace))?;
            }
        }
        RelationshipAction::Blocked => {
            relationship_repo::delete_both(&tx, claims.sub, target_id)
                .await
                .map_err(|err| map_store_error(err, &trace))?;
            relationship_repo::upsert(&tx, claims.sub, target_id, RelationshipKind::Blocked)
                .await
                .map_err(|err| map_store_error(err, &trace))?;
        }
    }

    tx.commit()
        .await
        .map_err(|err| map_store_error(drocsid_store::StoreError::Db(err), &trace))?;

    Ok(StatusCode::NO_CONTENT)
}

/// Removes a friend, cancels a request, or unblocks a user.
#[utoipa::path(
    delete,
    path = "/v1/relationships/{user_id}",
    tag = "relationships",
    security(("bearer_auth" = [])),
    params(("user_id" = String, Path, description = "Target user UUID")),
    responses(
        (status = 204, description = "Relationship removed"),
        (status = 400, description = "Invalid input", body = drocsid_protocol::ProblemDetails)
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(raw_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (claims, trace) = authenticated(&state, &headers)?;
    let target_id =
        Uuid::parse_str(&raw_id).map_err(|_| ApiError::invalid_input("invalid user id", &trace))?;

    let db = app_db(&state, &trace)?;
    let tx = drocsid_store::transaction_for_user(db, claims.sub, &trace)
        .await
        .map_err(|err| map_store_error(err, &trace))?;

    relationship_repo::delete_both(&tx, claims.sub, target_id)
        .await
        .map_err(|err| map_store_error(err, &trace))?;

    tx.commit()
        .await
        .map_err(|err| map_store_error(drocsid_store::StoreError::Db(err), &trace))?;

    Ok(StatusCode::NO_CONTENT)
}
