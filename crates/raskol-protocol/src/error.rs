use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

/// Canonical error codes shared across REST (`problem+json`) and WebSocket (`error`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Unauthorized,
    InvalidCredentials,
    InvalidInput,
    EmailNotVerified,
    MfaInvalid,
    MfaNotEnabled,
    ChallengeExpired,
    MissingPermission,
    NotFound,
    Conflict,
    OfferInFlight,
    RoomFull,
    RateLimited,
    PayloadTooLarge,
    UnsupportedCodec,
    SessionExpired,
    Revoked,
    Internal,
}

/// RFC 9457 / `application/problem+json` error response payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct ProblemDetails {
    #[serde(rename = "type")]
    pub problem_type: String,
    pub title: String,
    pub status: u16,
    pub detail: String,
    pub trace_id: String,
    pub code: ErrorCode,
    #[ts(optional, type = "number")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
}

/// WebSocket `error` message `data` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct WsErrorData {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    #[ts(optional, type = "number")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_uses_snake_case() {
        let serialized = serde_json::to_string(&ErrorCode::OfferInFlight).expect("serialize");
        assert_eq!(serialized, "\"offer_in_flight\"");
    }

    #[test]
    fn problem_details_omits_optional_retry_when_none() {
        let problem = ProblemDetails {
            problem_type: "https://raskol.dev/errors/not_found".to_owned(),
            title: "Not Found".to_owned(),
            status: 404,
            detail: "Resource does not exist".to_owned(),
            trace_id: "01933f00-0000-7000-8000-000000000001".to_owned(),
            code: ErrorCode::NotFound,
            retry_after_ms: None,
        };
        let value = serde_json::to_value(&problem).expect("serialize");
        assert!(value.get("retry_after_ms").is_none());
        assert_eq!(value["type"], "https://raskol.dev/errors/not_found");
        assert_eq!(value["code"], "not_found");
    }
}
