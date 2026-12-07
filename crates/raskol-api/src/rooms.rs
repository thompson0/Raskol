//! Room REST endpoints: create, inspect, join and close.
//!
//! Rooms live in memory on the worker for now; persistence waits for the
//! guilds/channels tables of 007. The join response carries the signed room
//! token that the media socket will require.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use raskol_protocol::RoomKind;
use raskol_protocol::{CreateRoomRequest, ErrorCode, JoinRoomResponse, RoomResponse};
use raskol_sfu::manager::ManagerError;
use raskol_sfu::room::{Role, Room, RoomError, RoomKind as SfuRoomKind, RoomLimits};
use uuid::Uuid;

use crate::auth::authenticated;
use crate::{ApiError, AppState};

/// Room token lifetime handed to clients (contract: `expires_in`).
pub const ROOM_TOKEN_TTL_SECS: u64 = 600;

/// Creates a room owned by the caller.
#[utoipa::path(
    post,
    path = "/v1/rooms",
    tag = "media",
    security(("bearer_auth" = [])),
    request_body = CreateRoomRequest,
    responses(
        (status = 201, description = "Room created", body = RoomResponse),
        (status = 401, description = "Missing or invalid token", body = raskol_protocol::ProblemDetails)
    )
)]
pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateRoomRequest>,
) -> Result<(StatusCode, Json<RoomResponse>), ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;

    let mut rooms = state
        .rooms
        .write()
        .map_err(|_| ApiError::internal(&trace))?;
    let id = rooms.create(claims.sub, to_sfu_kind(request.kind), RoomLimits::default());
    let room = rooms.get(&id).ok_or_else(|| ApiError::internal(&trace))?;

    Ok((StatusCode::CREATED, Json(to_response(room, request.kind))))
}

/// Returns a room's public state.
#[utoipa::path(
    get,
    path = "/v1/rooms/{id}",
    tag = "media",
    security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Room id")),
    responses(
        (status = 200, description = "Room", body = RoomResponse),
        (status = 404, description = "Room not found", body = raskol_protocol::ProblemDetails)
    )
)]
pub async fn get_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<Uuid>,
) -> Result<Json<RoomResponse>, ApiError> {
    let (_claims, trace) = authenticated(&state, &headers).await?;

    let rooms = state.rooms.read().map_err(|_| ApiError::internal(&trace))?;
    let room = rooms
        .get(&room_id)
        .ok_or_else(|| ApiError::not_found("room not found", &trace))?;

    Ok(Json(to_response(room, from_sfu_kind(room.kind()))))
}

/// Joins a room and returns the room token for the media socket.
#[utoipa::path(
    post,
    path = "/v1/rooms/{id}/join",
    tag = "media",
    security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Room id")),
    responses(
        (status = 200, description = "Joined", body = JoinRoomResponse),
        (status = 404, description = "Room not found", body = raskol_protocol::ProblemDetails),
        (status = 409, description = "Room full or closed", body = raskol_protocol::ProblemDetails)
    )
)]
pub async fn join(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<Uuid>,
) -> Result<Json<JoinRoomResponse>, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;

    let role = {
        let mut rooms = state
            .rooms
            .write()
            .map_err(|_| ApiError::internal(&trace))?;
        let room = rooms
            .get_mut(&room_id)
            .ok_or_else(|| ApiError::not_found("room not found", &trace))?;

        room.join(claims.sub, Role::Participant)
            .map_err(|error| map_room_error(error, &trace))?;
        room.role_of(claims.sub).unwrap_or(Role::Participant)
    };

    let auth = state
        .auth
        .as_ref()
        .ok_or_else(|| ApiError::service_unavailable("auth is not configured", &trace))?;
    let room_token = auth
        .issue_room_token(claims.sub, room_id, role_name(role), ROOM_TOKEN_TTL_SECS)
        .map_err(|_| ApiError::internal(&trace))?;

    Ok(Json(JoinRoomResponse {
        room_id,
        room_token,
        ws_url: "/v1/ws".to_owned(),
        expires_in: ROOM_TOKEN_TTL_SECS,
    }))
}

/// Closes a room. Only the host may do it; the room stays readable.
#[utoipa::path(
    delete,
    path = "/v1/rooms/{id}",
    tag = "media",
    security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Room id")),
    responses(
        (status = 204, description = "Room closed"),
        (status = 403, description = "Only the host may close", body = raskol_protocol::ProblemDetails),
        (status = 404, description = "Room not found", body = raskol_protocol::ProblemDetails)
    )
)]
pub async fn close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let (claims, trace) = authenticated(&state, &headers).await?;

    let mut rooms = state
        .rooms
        .write()
        .map_err(|_| ApiError::internal(&trace))?;
    rooms
        .close(&room_id, claims.sub)
        .map_err(|error| match error {
            ManagerError::NotFound => ApiError::not_found("room not found", &trace),
            ManagerError::Closed => ApiError::conflict("room is closed", &trace),
            ManagerError::Room(RoomError::NotHost) => {
                ApiError::forbidden("only the host may close the room", &trace)
            }
            ManagerError::Room(_) => ApiError::internal(&trace),
        })?;

    Ok(StatusCode::NO_CONTENT)
}

/// Seconds since the Unix epoch, used to stamp the room token.
pub fn now_unix() -> Result<u64, std::time::SystemTimeError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
}

fn to_response(room: &Room, kind: RoomKind) -> RoomResponse {
    RoomResponse {
        id: room.id(),
        kind,
        participants: room.participants() as u32,
        publishers: room.publishers() as u32,
        closed: room.is_closed(),
    }
}

fn to_sfu_kind(kind: RoomKind) -> SfuRoomKind {
    match kind {
        RoomKind::Link => SfuRoomKind::Link,
        RoomKind::DmCall => SfuRoomKind::DmCall,
    }
}

fn from_sfu_kind(kind: SfuRoomKind) -> RoomKind {
    match kind {
        SfuRoomKind::Link => RoomKind::Link,
        SfuRoomKind::DmCall => RoomKind::DmCall,
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Host => "host",
        Role::Participant => "participant",
        Role::Viewer => "viewer",
    }
}

fn map_room_error(error: RoomError, trace: &str) -> ApiError {
    match error {
        RoomError::Full => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::RoomFull,
            "room is full",
            trace,
        ),
        RoomError::Closed => ApiError::conflict("room is closed", trace),
        RoomError::Banned => ApiError::forbidden("banned from this room", trace),
        RoomError::PublishersFull => ApiError::conflict("no free publisher slot", trace),
        RoomError::NotParticipant | RoomError::NotHost => {
            ApiError::forbidden("not allowed in this room", trace)
        }
    }
}
