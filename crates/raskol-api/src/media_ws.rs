//! Media socket: one WebSocket per participant, authenticated by a room token.
//!
//! The socket carries signalling only — SDP and candidates. Media never touches
//! this path; RTP goes over the worker's UDP socket (ADR-008).

use std::time::Instant;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use raskol_auth::RoomClaims;
use raskol_rtc::engine::PeerSession;
use serde::{Deserialize, Serialize};

use crate::auth::{bearer_token, map_auth_error, trace_id};
use crate::{ApiError, AppState};

/// Messages a client may send on the media socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Offer for the publishing peer connection.
    PublishOffer { sdp: String },
    /// Trickled ICE candidate; the engine takes them as they arrive.
    IceCandidate { candidate: String },
    /// Pauses or resumes the subscription.
    TrackPause {
        mid: String,
        rid: Option<String>,
        paused: bool,
    },
    /// Requests a simulcast layer; the next forwarded packet must be a keyframe.
    TrackLayer { mid: String, rid: String },
    /// Leaves the room; the socket closes.
    Leave,
}

/// Messages the server sends back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Answer to `publish_offer`.
    PublishAnswer { sdp: String },
    /// The subscription changed as requested.
    TrackUpdated {
        mid: String,
        rid: Option<String>,
        paused: bool,
    },
    /// The offer could not be accepted.
    Error { code: String },
}

/// Token as sent by a browser, which cannot set an `Authorization` header.
#[derive(Debug, serde::Deserialize)]
pub struct WsAuth {
    pub token: Option<String>,
}

/// Upgrades an authenticated request to the media socket.
pub async fn media_socket(
    State(state): State<AppState>,
    Query(query): Query<WsAuth>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, ApiError> {
    let trace = trace_id(&headers);
    let auth = state
        .auth
        .as_ref()
        .ok_or_else(|| ApiError::service_unavailable("auth is not configured", &trace))?;

    // Browsers cannot set headers on a WebSocket, so the query string is the
    // documented path for them; native clients use the bearer header.
    let token = bearer_token(&headers)
        .map(str::to_owned)
        .or(query.token)
        .ok_or_else(|| ApiError::unauthorized("missing room token", &trace))?;
    let token = token.as_str();
    let claims = auth
        .verify_room_token(token)
        .map_err(|error| map_auth_error(error, &trace))?;

    // The room must still exist and the token must point at it.
    {
        let rooms = state.rooms.read().map_err(|_| ApiError::internal(&trace))?;
        let room = rooms
            .get(&claims.room_id)
            .ok_or_else(|| ApiError::not_found("room not found", &trace))?;
        if room.is_closed() {
            return Err(ApiError::conflict("room is closed", &trace));
        }
    }

    Ok(ws.on_upgrade(move |socket| run(socket, claims, trace)))
}

async fn run(mut socket: WebSocket, claims: RoomClaims, trace: String) {
    let mut session = PeerSession::new(Instant::now());
    let mut subscription = raskol_sfu::subscription::SubscriptionState::new();

    while let Some(Ok(message)) = socket.recv().await {
        let Message::Text(text) = message else {
            continue;
        };

        let Ok(client) = serde_json::from_str::<ClientMessage>(&text) else {
            send(
                &mut socket,
                &ServerMessage::Error {
                    code: "invalid_message".to_owned(),
                },
            )
            .await;
            continue;
        };

        match client {
            ClientMessage::PublishOffer { sdp } => {
                let reply = match session.accept_offer(&sdp) {
                    Ok(answer) => ServerMessage::PublishAnswer { sdp: answer },
                    Err(error) => {
                        tracing::warn!(
                            trace_id = %trace,
                            room_id = %claims.room_id,
                            error = %error,
                            "media offer rejected"
                        );
                        ServerMessage::Error {
                            code: "invalid_offer".to_owned(),
                        }
                    }
                };
                send(&mut socket, &reply).await;
            }
            ClientMessage::IceCandidate { candidate } => {
                if session.add_remote_candidate(&candidate).is_err() {
                    send(
                        &mut socket,
                        &ServerMessage::Error {
                            code: "invalid_candidate".to_owned(),
                        },
                    )
                    .await;
                }
            }
            ClientMessage::TrackPause { mid, rid, paused } => {
                if paused {
                    subscription.pause();
                } else {
                    subscription.resume();
                }
                send(
                    &mut socket,
                    &ServerMessage::TrackUpdated {
                        mid,
                        rid,
                        paused: subscription.is_paused(),
                    },
                )
                .await;
            }
            ClientMessage::TrackLayer { mid, rid } => {
                if subscription.select_layer(&rid) {
                    tracing::info!(
                        trace_id = %trace,
                        mid = %mid,
                        rid = %rid,
                        "layer requested; waiting for a keyframe"
                    );
                }
                send(
                    &mut socket,
                    &ServerMessage::TrackUpdated {
                        mid,
                        rid: Some(rid),
                        paused: subscription.is_paused(),
                    },
                )
                .await;
            }
            ClientMessage::Leave => break,
        }
    }

    tracing::info!(trace_id = %trace, room_id = %claims.room_id, "media socket closed");
}

async fn send(socket: &mut WebSocket, message: &ServerMessage) {
    if let Ok(text) = serde_json::to_string(message) {
        let _ = socket.send(Message::Text(text.into())).await;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{ClientMessage, ServerMessage};

    #[test]
    fn parses_a_publish_offer() {
        let raw = r#"{"type":"publish_offer","sdp":"v=0\r\n"}"#;
        let message: ClientMessage = serde_json::from_str(raw).expect("parse");
        assert!(matches!(message, ClientMessage::PublishOffer { .. }));
    }

    #[test]
    fn parses_leave_and_candidates() {
        assert_eq!(
            serde_json::from_str::<ClientMessage>(r#"{"type":"leave"}"#).expect("leave"),
            ClientMessage::Leave
        );
        assert!(serde_json::from_str::<ClientMessage>(
            r#"{"type":"ice_candidate","candidate":"candidate:1 1 udp 1 127.0.0.1 5000 typ host"}"#
        )
        .is_ok());
    }

    #[test]
    fn parses_track_pause_and_track_layer() {
        let pause: ClientMessage =
            serde_json::from_str(r#"{"type":"track_pause","mid":"0","rid":"h","paused":true}"#)
                .expect("pause");
        assert!(matches!(
            pause,
            ClientMessage::TrackPause { paused: true, .. }
        ));

        let layer: ClientMessage =
            serde_json::from_str(r#"{"type":"track_layer","mid":"0","rid":"l"}"#).expect("layer");
        assert!(matches!(layer, ClientMessage::TrackLayer { .. }));
    }

    #[test]
    fn serialises_the_answer_with_the_contract_tag() {
        let text = serde_json::to_string(&ServerMessage::PublishAnswer {
            sdp: "v=0".to_owned(),
        })
        .expect("serialise");
        assert!(text.contains(r#""type":"publish_answer""#));
    }
}
