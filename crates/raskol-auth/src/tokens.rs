//! Ed25519 access tokens and opaque refresh/e-mail tokens.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AuthError;

/// Number of random bytes in an opaque token (256 bits).
const OPAQUE_TOKEN_BYTES: usize = 32;

/// SHA-256 digest of an opaque token, stored in `auth.auth_tokens.token_hash`.
pub type TokenHash = [u8; 32];

/// Access-token claims; `sub` is the user ID and `jti` enables revocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessClaims {
    pub iss: String,
    pub sub: Uuid,
    pub aud: String,
    pub jti: Uuid,
    pub iat: u64,
    pub exp: u64,
}

/// Audience of a room join token; it cannot be used as an access token.
pub const ROOM_AUDIENCE: &str = "room";

/// Claims of a room join token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomClaims {
    pub iss: String,
    pub sub: Uuid,
    pub aud: String,
    pub room_id: Uuid,
    /// `host`, `participant` or `viewer`.
    pub role: String,
    pub jti: Uuid,
    pub iat: u64,
    pub exp: u64,
}

/// A signed access token and the claims it carries.
#[derive(Clone, PartialEq, Eq)]
pub struct IssuedAccessToken {
    pub token: String,
    pub claims: AccessClaims,
}

/// Ed25519 key material loaded from PEM.
#[derive(Clone)]
pub struct AuthKeys {
    encoding: EncodingKey,
    decoding: DecodingKey,
    kid: Option<String>,
}

impl AuthKeys {
    /// Builds keys from PKCS#8 private PEM and SubjectPublicKeyInfo public PEM.
    pub fn from_pem(
        private_pem: &[u8],
        public_pem: &[u8],
        kid: Option<String>,
    ) -> Result<Self, AuthError> {
        let encoding = EncodingKey::from_ed_pem(private_pem)
            .map_err(|err| AuthError::InvalidKey(err.to_string()))?;
        let decoding = DecodingKey::from_ed_pem(public_pem)
            .map_err(|err| AuthError::InvalidKey(err.to_string()))?;

        Ok(Self {
            encoding,
            decoding,
            kid,
        })
    }

    /// Builds keys from PKCS#8 private DER and the raw 32-byte Ed25519 public key.
    ///
    /// The RustCrypto backend used by `jsonwebtoken` expects the public key without the
    /// SubjectPublicKeyInfo wrapper.
    pub fn from_der(
        private_der: &[u8],
        public_key: &[u8; 32],
        kid: Option<String>,
    ) -> Result<Self, AuthError> {
        if private_der.is_empty() {
            return Err(AuthError::InvalidKey("empty key material".to_owned()));
        }

        Ok(Self {
            encoding: EncodingKey::from_ed_der(private_der),
            decoding: DecodingKey::from_ed_der(public_key),
            kid,
        })
    }

    /// Reads PEM key files from disk; paths come from configuration, never from code.
    pub fn from_files(
        private_path: &Path,
        public_path: &Path,
        kid: Option<String>,
    ) -> Result<Self, AuthError> {
        let private_pem = std::fs::read(private_path).map_err(|err| {
            AuthError::InvalidKey(format!("read {}: {err}", private_path.display()))
        })?;
        let public_pem = std::fs::read(public_path).map_err(|err| {
            AuthError::InvalidKey(format!("read {}: {err}", public_path.display()))
        })?;

        Self::from_pem(&private_pem, &public_pem, kid)
    }

    /// Key ID advertised in the JWT header for rotation.
    pub fn kid(&self) -> Option<&str> {
        self.kid.as_deref()
    }
}

/// Issues and validates short-lived Ed25519 access tokens.
#[derive(Clone)]
pub struct AccessTokenIssuer {
    keys: AuthKeys,
    issuer: String,
    audience: String,
    ttl_secs: u64,
}

impl AccessTokenIssuer {
    /// Builds an issuer from caller-supplied configuration.
    pub fn new(
        keys: AuthKeys,
        issuer: impl Into<String>,
        audience: impl Into<String>,
        ttl_secs: u64,
    ) -> Result<Self, AuthError> {
        if ttl_secs == 0 {
            return Err(AuthError::InvalidKey(
                "access token ttl must be greater than zero".to_owned(),
            ));
        }

        Ok(Self {
            keys,
            issuer: issuer.into(),
            audience: audience.into(),
            ttl_secs,
        })
    }

    /// Issues a token for `user_id` using the current clock.
    pub fn issue(&self, user_id: Uuid) -> Result<IssuedAccessToken, AuthError> {
        self.issue_at(user_id, unix_now()?)
    }

    /// Issues a token with an explicit issue time; useful for tests and backfills.
    pub fn issue_at(
        &self,
        user_id: Uuid,
        issued_at_secs: u64,
    ) -> Result<IssuedAccessToken, AuthError> {
        let claims = AccessClaims {
            iss: self.issuer.clone(),
            sub: user_id,
            aud: self.audience.clone(),
            jti: Uuid::now_v7(),
            iat: issued_at_secs,
            exp: issued_at_secs.saturating_add(self.ttl_secs),
        };

        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = self.keys.kid.clone();

        let token = encode(&header, &claims, &self.keys.encoding)
            .map_err(|err| AuthError::InvalidKey(err.to_string()))?;

        Ok(IssuedAccessToken { token, claims })
    }

    /// Issues a room join token for `user_id` in `room_id`.
    pub fn issue_room(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        role: &str,
        issued_at_secs: u64,
        ttl_secs: u64,
    ) -> Result<String, AuthError> {
        let claims = RoomClaims {
            iss: self.issuer.clone(),
            sub: user_id,
            aud: ROOM_AUDIENCE.to_owned(),
            room_id,
            role: role.to_owned(),
            jti: Uuid::now_v7(),
            iat: issued_at_secs,
            exp: issued_at_secs.saturating_add(ttl_secs),
        };

        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = self.keys.kid.clone();

        encode(&header, &claims, &self.keys.encoding)
            .map_err(|err| AuthError::InvalidKey(err.to_string()))
    }

    /// Validates a room join token, refusing tokens with another audience.
    pub fn verify_room(&self, token: &str) -> Result<RoomClaims, AuthError> {
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.set_audience(&[ROOM_AUDIENCE]);
        validation.set_issuer(&[self.issuer.as_str()]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.validate_exp = true;
        validation.leeway = 0;

        decode::<RoomClaims>(token, &self.keys.decoding, &validation)
            .map(|data| data.claims)
            .map_err(|err| match err.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => AuthError::ExpiredToken,
                _ => AuthError::InvalidToken,
            })
    }

    /// Validates signature, issuer, audience, expiry, and required claims.
    pub fn verify(&self, token: &str) -> Result<AccessClaims, AuthError> {
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.set_audience(&[self.audience.as_str()]);
        validation.set_issuer(&[self.issuer.as_str()]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.validate_exp = true;
        validation.leeway = 0;

        decode::<AccessClaims>(token, &self.keys.decoding, &validation)
            .map(|data| data.claims)
            .map_err(|err| match err.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => AuthError::ExpiredToken,
                _ => AuthError::InvalidToken,
            })
    }
}

/// Opaque token sent to the client; only the digest is persisted.
#[derive(Clone, PartialEq, Eq)]
pub struct OpaqueToken {
    value: String,
    hash: TokenHash,
}

impl OpaqueToken {
    /// Generates a new 256-bit token and its digest.
    pub fn generate() -> Self {
        let bytes: [u8; OPAQUE_TOKEN_BYTES] = rand::random();
        let value = URL_SAFE_NO_PAD.encode(bytes);
        let hash = digest_opaque_token(&value);
        Self { value, hash }
    }

    /// Token value returned to the client once.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Digest to store in the database.
    pub fn hash(&self) -> &TokenHash {
        &self.hash
    }
}

/// Computes the SHA-256 digest used to look up opaque tokens.
pub fn digest_opaque_token(value: &str) -> TokenHash {
    Sha256::digest(value.as_bytes()).into()
}

fn unix_now() -> Result<u64, AuthError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .map_err(|_| AuthError::Clock)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;
    use ed25519_dalek::pkcs8::EncodePrivateKey;

    fn test_key() -> (Vec<u8>, [u8; 32]) {
        let seed: [u8; 32] = rand::random();
        let signing = SigningKey::from_bytes(&seed);
        let private = signing
            .to_pkcs8_der()
            .expect("encode private key")
            .as_bytes()
            .to_vec();
        (private, signing.verifying_key().to_bytes())
    }

    #[test]
    fn room_tokens_are_typed_and_audience_separated() {
        let issuer = issuer(None, "api", 600);
        let user = Uuid::now_v7();
        let room = Uuid::now_v7();

        let token = issuer
            .issue_room(user, room, "participant", unix_now().expect("clock"), 600)
            .expect("room token");

        let claims = issuer.verify_room(&token).expect("verify room");
        assert_eq!(claims.room_id, room);
        assert_eq!(claims.sub, user);
        assert_eq!(claims.role, "participant");
        assert_eq!(claims.aud, ROOM_AUDIENCE);

        // A room token must not open an authenticated API call.
        assert!(issuer.verify(&token).is_err());
    }

    fn issuer(kid: Option<&str>, audience: &str, ttl_secs: u64) -> AccessTokenIssuer {
        let (private, public) = test_key();
        let keys = AuthKeys::from_der(&private, &public, kid.map(str::to_owned)).expect("keys");
        AccessTokenIssuer::new(keys, "raskol-test", audience, ttl_secs).expect("issuer")
    }

    #[test]
    fn issues_and_verifies_an_access_token() {
        let issuer = issuer(Some("test-kid"), "api", 600);
        let user_id = Uuid::now_v7();

        let issued = issuer.issue(user_id).expect("issue");
        let claims = issuer.verify(&issued.token).expect("verify");

        assert_eq!(claims.sub, user_id);
        assert_eq!(claims.aud, "api");
        assert_eq!(claims.iss, "raskol-test");
        assert_eq!(claims, issued.claims);
    }

    #[test]
    fn rejects_an_expired_token() {
        let issuer = issuer(None, "api", 1);
        let issued_at = unix_now().expect("clock") - 60;
        let issued = issuer.issue_at(Uuid::now_v7(), issued_at).expect("issue");

        assert!(matches!(
            issuer.verify(&issued.token),
            Err(AuthError::ExpiredToken)
        ));
    }

    #[test]
    fn rejects_a_token_for_another_audience() {
        let (private, public) = test_key();
        let first = AccessTokenIssuer::new(
            AuthKeys::from_der(&private, &public, None).expect("keys"),
            "raskol-test",
            "api",
            600,
        )
        .expect("issuer");
        let second = AccessTokenIssuer::new(
            AuthKeys::from_der(&private, &public, None).expect("keys"),
            "raskol-test",
            "sfu",
            600,
        )
        .expect("issuer");

        let issued = first.issue(Uuid::now_v7()).expect("issue");
        assert!(matches!(
            second.verify(&issued.token),
            Err(AuthError::InvalidToken)
        ));
    }

    #[test]
    fn rejects_a_tampered_token() {
        let issuer = issuer(None, "api", 600);
        let mut issued = issuer.issue(Uuid::now_v7()).expect("issue");
        issued.token.push('x');

        assert!(matches!(
            issuer.verify(&issued.token),
            Err(AuthError::InvalidToken)
        ));
    }

    #[test]
    fn opaque_tokens_are_unique_and_hashable() {
        let first = OpaqueToken::generate();
        let second = OpaqueToken::generate();

        assert_ne!(first.value(), second.value());
        assert_ne!(first.hash(), second.hash());
        assert_eq!(first.hash(), &digest_opaque_token(first.value()));
    }
}
