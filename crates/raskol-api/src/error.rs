use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use raskol_domain::DomainError;
use raskol_protocol::{ErrorCode, ProblemDetails};

/// HTTP error wrapper rendering RFC 9457 `application/problem+json` responses.
#[derive(Debug)]
pub struct ApiError {
    pub problem: ProblemDetails,
}

impl ApiError {
    /// Builds an RFC 9457 problem from a status and domain error code.
    pub fn new(
        status: StatusCode,
        code: ErrorCode,
        detail: impl Into<String>,
        trace_id: impl Into<String>,
    ) -> Self {
        let title = status.canonical_reason().unwrap_or("Error").to_owned();

        Self {
            problem: ProblemDetails {
                problem_type: format!("https://raskol.dev/errors/{}", error_code_slug(code)),
                title,
                status: status.as_u16(),
                detail: detail.into(),
                trace_id: trace_id.into(),
                code,
                retry_after_ms: None,
            },
        }
    }

    /// 400 for payload validation failures.
    pub fn invalid_input(detail: impl Into<String>, trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidInput,
            detail,
            trace_id,
        )
    }

    /// 401 for a failed password or unknown account; never reveals which one.
    pub fn invalid_credentials(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            ErrorCode::InvalidCredentials,
            "invalid email or password",
            trace_id,
        )
    }

    /// 401 for a missing, invalid, or expired token.
    pub fn unauthorized(detail: impl Into<String>, trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            ErrorCode::Unauthorized,
            detail,
            trace_id,
        )
    }

    /// 404 for missing or hidden resources.
    pub fn not_found(detail: impl Into<String>, trace_id: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, ErrorCode::NotFound, detail, trace_id)
    }

    /// 403 for blocked or unauthorized actions.
    pub fn forbidden(detail: impl Into<String>, trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            ErrorCode::MissingPermission,
            detail,
            trace_id,
        )
    }

    /// 409 for unique-field or state conflicts.
    pub fn conflict(detail: impl Into<String>, trace_id: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, ErrorCode::Conflict, detail, trace_id)
    }

    /// 503 when an optional subsystem (for example auth) was not configured.
    pub fn service_unavailable(detail: impl Into<String>, trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::Internal,
            detail,
            trace_id,
        )
    }

    /// 500 with a generic message; details belong in logs, not responses.
    pub fn internal(trace_id: impl Into<String>) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Internal,
            "internal error",
            trace_id,
        )
    }

    /// 429 when a rate-limit window is exhausted.
    pub fn rate_limited(retry_after_ms: u64, trace_id: impl Into<String>) -> Self {
        let mut error = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            ErrorCode::RateLimited,
            "too many requests",
            trace_id,
        );
        error.problem.retry_after_ms = Some(retry_after_ms);
        error
    }

    /// Builds a `ProblemDetails` response from a domain error and request `trace_id`.
    pub fn from_domain(err: &DomainError, trace_id: impl Into<String>) -> Self {
        let status = err.http_status();
        let code = err.error_code();
        let title = StatusCode::from_u16(status)
            .ok()
            .and_then(|s| s.canonical_reason())
            .unwrap_or("Error")
            .to_owned();

        Self {
            problem: ProblemDetails {
                problem_type: format!("https://raskol.dev/errors/{}", error_code_slug(code)),
                title,
                status,
                detail: err.to_string(),
                trace_id: trace_id.into(),
                code,
                retry_after_ms: err.retry_after_ms(),
            },
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.problem.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = (status, Json(self.problem)).into_response();
        response.headers_mut().insert(
            http::header::CONTENT_TYPE,
            http::HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}

fn error_code_slug(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::Unauthorized => "unauthorized",
        ErrorCode::InvalidCredentials => "invalid_credentials",
        ErrorCode::InvalidInput => "invalid_input",
        ErrorCode::EmailNotVerified => "email_not_verified",
        ErrorCode::MfaInvalid => "mfa_invalid",
        ErrorCode::MfaNotEnabled => "mfa_not_enabled",
        ErrorCode::ChallengeExpired => "challenge_expired",
        ErrorCode::MissingPermission => "missing_permission",
        ErrorCode::NotFound => "not_found",
        ErrorCode::Conflict => "conflict",
        ErrorCode::OfferInFlight => "offer_in_flight",
        ErrorCode::RoomFull => "room_full",
        ErrorCode::RateLimited => "rate_limited",
        ErrorCode::PayloadTooLarge => "payload_too_large",
        ErrorCode::UnsupportedCodec => "unsupported_codec",
        ErrorCode::SessionExpired => "session_expired",
        ErrorCode::Revoked => "revoked",
        ErrorCode::Internal => "internal",
    }
}
