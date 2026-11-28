//! Account WebSocket gateway: auth on upgrade, `session.ready`, and presence.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use raskol_cache::CacheClient;
use raskol_gateway::{GatewayHub, PRESENCE_TTL_SECS, presence_key};
use raskol_protocol::{
    EmptyData, ErrorCode, PresenceSetData, PresenceStatus, PresenceUpdatedData, SessionReadyData,
    UserSummary, WsEnvelope, WsErrorData,
};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::auth::{authenticated, map_auth_error};
use crate::{ApiError, AppState};

/// Upgrades an authenticated request to the account gateway.
pub async fn gateway(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, ApiError> {
    let (claims, trace) = authenticated(&state, &headers)?;
    let auth = state
        .auth
        .as_ref()
        .ok_or_else(|| ApiError::service_unavailable("auth is not configured", &trace))?;
    let (user, _) = auth
        .self_user(claims.sub)
        .await
        .map_err(|error| map_auth_error(error, &trace))?;
    let cache = state
        .cache
        .clone()
        .ok_or_else(|| ApiError::service_unavailable("presence requires Redis", &trace))?;

    let summary = UserSummary {
        id: user.id,
        handle: user.handle,
        display_name: user.display_name,
        avatar_url: user.avatar_url,
        is_guest: user.is_guest,
    };

    Ok(ws.on_upgrade(move |socket| handle_socket(socket, summary, cache, state.gateway.clone())))
}

async fn handle_socket(
    mut socket: WebSocket,
    user: UserSummary,
    cache: CacheClient,
    hub: GatewayHub,
) {
    let mut receiver = hub.subscribe();

    let ready = WsEnvelope::new(
        Uuid::now_v7(),
        "session.ready",
        now_ms(),
        SessionReadyData {
            session_id: Uuid::now_v7(),
            user: user.clone(),
        },
    );
    if send_json(&mut socket, &ready).await.is_err() {
        return;
    }

    let mut status = PresenceStatus::Online;
    let mut activity: Option<String> = None;

    if let Err(error) = persist_presence(&cache, user.id, status, activity.as_deref()).await {
        tracing::warn!(%error, "failed to persist initial presence");
    }
    hub.publish(PresenceUpdatedData {
        user_id: user.id,
        status,
        activity: activity.clone(),
    });

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let Some(Ok(message)) = incoming else { break };
                match message {
                    Message::Text(text) => {
                        if !handle_text(
                            &mut socket,
                            text.as_str(),
                            user.id,
                            &cache,
                            &hub,
                            &mut status,
                            &mut activity,
                        )
                        .await
                        {
                            break;
                        }
                    }
                    Message::Ping(payload) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            event = receiver.recv() => {
                match event {
                    Ok(event) => {
                        let envelope = WsEnvelope::new(
                            Uuid::now_v7(),
                            "presence.updated",
                            now_ms(),
                            event,
                        );
                        if send_json(&mut socket, &envelope).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        }
    }

    // Presence expires through the Redis TTL; no offline status exists in the v1 contract.
}

async fn handle_text(
    socket: &mut WebSocket,
    text: &str,
    user_id: Uuid,
    cache: &CacheClient,
    hub: &GatewayHub,
    status: &mut PresenceStatus,
    activity: &mut Option<String>,
) -> bool {
    let parsed: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => {
            return send_json(
                socket,
                &error_envelope(
                    Uuid::now_v7(),
                    ErrorCode::InvalidInput,
                    "message is not valid JSON",
                ),
            )
            .await
            .is_ok();
        }
    };

    let id = parsed
        .get("id")
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .unwrap_or_else(Uuid::now_v7);

    if parsed.get("v").and_then(Value::as_u64) != Some(1) {
        return send_json(
            socket,
            &error_envelope(id, ErrorCode::InvalidInput, "unsupported envelope version"),
        )
        .await
        .is_ok();
    }

    let message_type = parsed.get("type").and_then(Value::as_str).unwrap_or("");
    match message_type {
        "ping" => {
            if let Err(error) = persist_presence(cache, user_id, *status, activity.as_deref()).await
            {
                tracing::warn!(%error, "failed to refresh presence");
            }
            let pong = WsEnvelope::new(id, "pong", now_ms(), EmptyData {});
            send_json(socket, &pong).await.is_ok()
        }
        "presence.set" => {
            let data = parsed.get("data").cloned().unwrap_or(Value::Null);
            let Ok(set) = serde_json::from_value::<PresenceSetData>(data) else {
                return send_json(
                    socket,
                    &error_envelope(id, ErrorCode::InvalidInput, "invalid presence.set payload"),
                )
                .await
                .is_ok();
            };

            *status = set.status;
            *activity = set.activity.clone();

            if let Err(error) = persist_presence(cache, user_id, *status, activity.as_deref()).await
            {
                tracing::warn!(%error, "failed to persist presence");
                return send_json(
                    socket,
                    &error_envelope(id, ErrorCode::Internal, "failed to persist presence"),
                )
                .await
                .is_ok();
            }

            if set.status != PresenceStatus::Invisible {
                hub.publish(PresenceUpdatedData {
                    user_id,
                    status: set.status,
                    activity: set.activity,
                });
            }
            true
        }
        "chat.send" => send_json(
            socket,
            &error_envelope(id, ErrorCode::Internal, "chat is not available yet"),
        )
        .await
        .is_ok(),
        other => send_json(
            socket,
            &error_envelope(
                id,
                ErrorCode::NotFound,
                &format!("unknown message type '{other}'"),
            ),
        )
        .await
        .is_ok(),
    }
}

async fn persist_presence(
    cache: &CacheClient,
    user_id: Uuid,
    status: PresenceStatus,
    activity: Option<&str>,
) -> Result<(), String> {
    let data = PresenceUpdatedData {
        user_id,
        status,
        activity: activity.map(str::to_owned),
    };
    let payload = serde_json::to_string(&data).map_err(|error| error.to_string())?;
    cache
        .set_ex(&presence_key(user_id), &payload, PRESENCE_TTL_SECS)
        .await
        .map_err(|error| error.to_string())
}

fn error_envelope(id: Uuid, code: ErrorCode, message: &str) -> WsEnvelope<WsErrorData> {
    WsEnvelope::new(
        id,
        "error",
        now_ms(),
        WsErrorData {
            code,
            message: message.to_owned(),
            retryable: false,
            retry_after_ms: None,
        },
    )
}

async fn send_json<T: Serialize>(
    socket: &mut WebSocket,
    envelope: &WsEnvelope<T>,
) -> Result<(), axum::Error> {
    let payload = serde_json::to_string(envelope).map_err(axum::Error::new)?;
    socket.send(Message::Text(payload.into())).await
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or_default()
}
