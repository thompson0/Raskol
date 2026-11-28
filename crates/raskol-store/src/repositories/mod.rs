//! RLS-aware repositories for the identity tables.
//!
//! Repositories do not open their own transactions. Callers choose the connection role
//! (`raskol_app` or `raskol_auth`) and, for app queries, bind the user with
//! [`crate::session::bind_session`] before calling them.

pub mod auth_tokens;
pub mod identities;
pub mod mfa;
pub mod relationships;
pub mod users;

use crate::StoreError;

/// Token kinds stored in `auth.auth_tokens.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    EmailVerify,
    PasswordReset,
    Refresh,
}

impl TokenKind {
    /// Database representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EmailVerify => "email_verify",
            Self::PasswordReset => "password_reset",
            Self::Refresh => "refresh",
        }
    }

    /// Parses a value read from the database.
    pub fn from_db(value: &str) -> Result<Self, StoreError> {
        match value {
            "email_verify" => Ok(Self::EmailVerify),
            "password_reset" => Ok(Self::PasswordReset),
            "refresh" => Ok(Self::Refresh),
            other => Err(StoreError::InvalidValue(format!(
                "unknown token kind '{other}'"
            ))),
        }
    }
}

/// Relationship kinds stored in `app.relationships.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationshipKind {
    Friend,
    RequestIn,
    RequestOut,
    Blocked,
}

impl RelationshipKind {
    /// Database representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Friend => "friend",
            Self::RequestIn => "request_in",
            Self::RequestOut => "request_out",
            Self::Blocked => "blocked",
        }
    }

    /// Parses a value read from the database.
    pub fn from_db(value: &str) -> Result<Self, StoreError> {
        match value {
            "friend" => Ok(Self::Friend),
            "request_in" => Ok(Self::RequestIn),
            "request_out" => Ok(Self::RequestOut),
            "blocked" => Ok(Self::Blocked),
            other => Err(StoreError::InvalidValue(format!(
                "unknown relationship kind '{other}'"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_kinds_round_trip() {
        for kind in [
            TokenKind::EmailVerify,
            TokenKind::PasswordReset,
            TokenKind::Refresh,
        ] {
            assert_eq!(TokenKind::from_db(kind.as_str()).expect("parse"), kind);
        }
        assert!(TokenKind::from_db("unknown").is_err());
    }

    #[test]
    fn relationship_kinds_round_trip() {
        for kind in [
            RelationshipKind::Friend,
            RelationshipKind::RequestIn,
            RelationshipKind::RequestOut,
            RelationshipKind::Blocked,
        ] {
            assert_eq!(
                RelationshipKind::from_db(kind.as_str()).expect("parse"),
                kind
            );
        }
        assert!(RelationshipKind::from_db("unknown").is_err());
    }
}
