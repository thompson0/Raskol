//! Identity flows built on the auth primitives and the identity repositories.
//!
//! The service owns the auth database pool. Callers receive entity models and tokens; mapping to
//! protocol DTOs stays in the API layer.

use std::sync::Arc;

use chrono::{Duration, Utc};
use raskol_cache::CacheClient;
use raskol_mail::Mailer;
use raskol_store::StoreError;
use raskol_store::entities::users;
use raskol_store::repositories::{
    TokenKind, auth_tokens, identities, mfa as mfa_repo, users as user_repo,
};
use sea_orm::entity::prelude::DateTimeWithTimeZone;
use sea_orm::{DatabaseConnection, SqlErr, TransactionTrait};
use uuid::Uuid;

use crate::email;
use crate::mfa::{
    Challenge, MfaRuntime, generate_recovery_codes, generate_totp_secret, hash_recovery_code,
};
use crate::{
    AccessClaims, AccessTokenIssuer, AuthError, OpaqueToken, PasswordHasher, digest_opaque_token,
};

/// Minimum password length accepted at registration.
pub const PASSWORD_MIN_LENGTH: usize = 8;
/// Maximum password length accepted at registration.
pub const PASSWORD_MAX_LENGTH: usize = 128;
/// Minimum handle length.
pub const HANDLE_MIN_LENGTH: usize = 2;
/// Maximum handle length.
pub const HANDLE_MAX_LENGTH: usize = 32;
/// Maximum display name length.
pub const DISPLAY_NAME_MAX_LENGTH: usize = 64;
/// Maximum e-mail length.
pub const EMAIL_MAX_LENGTH: usize = 254;

/// Registration input.
#[derive(Debug, Clone, Copy)]
pub struct RegisterInput<'a> {
    pub email: &'a str,
    pub handle: &'a str,
    pub password: &'a str,
    pub display_name: &'a str,
}

/// Session returned by login and guest entry.
pub struct IssuedSession {
    pub user: users::Model,
    pub email_verified: bool,
    pub access_token: String,
    pub refresh_token: String,
}

/// Token pair returned by refresh rotation.
pub struct RefreshedTokens {
    pub access_token: String,
    pub refresh_token: String,
}

/// Login result: a session or a short-lived MFA challenge.
pub enum LoginOutcome {
    Session(Box<IssuedSession>),
    MfaRequired {
        challenge_token: String,
        expires_in: u64,
    },
}

/// TOTP enrollment data returned once.
pub struct TotpEnrollment {
    pub secret: String,
    pub otpauth_url: String,
}

/// Account flows: registration, login, guests, refresh rotation, and MFA.
#[derive(Clone)]
pub struct AuthService {
    auth_db: DatabaseConnection,
    passwords: PasswordHasher,
    issuer: AccessTokenIssuer,
    refresh_ttl_secs: u64,
    mfa: Option<MfaRuntime>,
    cache: Option<CacheClient>,
    mailer: Option<Arc<dyn Mailer>>,
    link_base: String,
}

impl AuthService {
    /// Builds the service from a caller-provided auth pool and token configuration.
    pub fn new(
        auth_db: DatabaseConnection,
        passwords: PasswordHasher,
        issuer: AccessTokenIssuer,
        refresh_ttl_secs: u64,
    ) -> Result<Self, AuthError> {
        if refresh_ttl_secs == 0 || i64::try_from(refresh_ttl_secs).is_err() {
            return Err(AuthError::InvalidKey(
                "refresh token ttl must fit in a positive i64".to_owned(),
            ));
        }

        Ok(Self {
            auth_db,
            passwords,
            issuer,
            refresh_ttl_secs,
            mfa: None,
            cache: None,
            mailer: None,
            link_base: String::new(),
        })
    }

    /// Attaches TOTP MFA support.
    pub fn with_mfa(mut self, mfa: MfaRuntime) -> Self {
        self.mfa = Some(mfa);
        self
    }

    /// Attaches transactional e-mail delivery and the public link base.
    pub fn with_mailer(mut self, mailer: Arc<dyn Mailer>, link_base: impl Into<String>) -> Self {
        self.mailer = Some(mailer);
        self.link_base = link_base.into();
        self
    }

    /// Attaches the cache used for the access-token denylist.
    ///
    /// Without it tokens cannot be revoked before they expire; the server always
    /// passes one when Redis is configured.
    pub fn with_cache(mut self, cache: CacheClient) -> Self {
        self.cache = Some(cache);
        self
    }

    /// Creates an account and its password identity. Tokens are issued on login.
    pub async fn register(&self, input: RegisterInput<'_>) -> Result<users::Model, AuthError> {
        let email = normalize_email(input.email)?;
        let handle = normalize_handle(input.handle)?;
        let display_name = normalize_display_name(input.display_name)?;
        validate_password(input.password)?;

        let password = input.password.to_owned();
        let passwords = self.passwords.clone();
        let secret_hash = tokio::task::spawn_blocking(move || passwords.hash(&password))
            .await
            .map_err(|err| AuthError::PasswordHash(err.to_string()))??;

        let user_id = Uuid::now_v7();
        let tx = self.auth_db.begin().await?;

        let user = user_repo::insert_user(
            &tx,
            user_repo::NewUser {
                id: user_id,
                handle: &handle,
                display_name: &display_name,
                email: Some(&email),
                is_guest: false,
            },
        )
        .await
        .map_err(map_registration_error)?;

        identities::insert_password_identity(&tx, Uuid::now_v7(), user_id, &email, &secret_hash)
            .await
            .map_err(map_registration_error)?;

        tx.commit().await?;

        // Registration succeeds even when the message cannot be sent; the user
        // can ask for another link later.
        if let Err(err) = self.request_email_verification(user_id).await {
            tracing::warn!(error = %err, "could not queue the verification e-mail");
        }

        Ok(user)
    }

    /// Verifies the password and either issues a session or returns an MFA challenge.
    pub async fn login(&self, email: &str, password: &str) -> Result<LoginOutcome, AuthError> {
        let email = normalize_email(email).map_err(|_| AuthError::InvalidCredentials)?;

        let identity = identities::find_password_identity(&self.auth_db, &email)
            .await?
            .ok_or(AuthError::InvalidCredentials)?;
        let Some(secret_hash) = identity.secret_hash.clone() else {
            return Err(AuthError::InvalidCredentials);
        };

        let password = password.to_owned();
        let passwords = self.passwords.clone();
        let valid = tokio::task::spawn_blocking(move || passwords.verify(&password, &secret_hash))
            .await
            .map_err(|err| AuthError::PasswordHash(err.to_string()))??;

        if !valid {
            return Err(AuthError::InvalidCredentials);
        }

        let user = user_repo::find_user_for_auth_by_id(&self.auth_db, identity.user_id)
            .await?
            .ok_or(AuthError::InvalidCredentials)?;

        if let Some(factor) = mfa_repo::find_totp(&self.auth_db, user.id).await?
            && factor.confirmed_at.is_some()
        {
            let mfa = self.mfa.as_ref().ok_or(AuthError::MfaNotConfigured)?;
            let (challenge_token, expires_in) = mfa.create_challenge(user.id).await?;
            return Ok(LoginOutcome::MfaRequired {
                challenge_token,
                expires_in,
            });
        }

        let email_verified = identity.email_verified_at.is_some();
        Ok(LoginOutcome::Session(Box::new(
            self.issue_session(user, email_verified).await?,
        )))
    }

    /// Creates a guest account with room-only scope. The device id is validated but not stored.
    pub async fn guest(&self, device_id: &str) -> Result<IssuedSession, AuthError> {
        if device_id.trim().is_empty() {
            return Err(AuthError::InvalidInput("device_id".to_owned()));
        }

        let user_id = Uuid::now_v7();
        let raw = Uuid::now_v7().simple().to_string();
        let handle = format!("guest_{}", &raw[20..]);

        let tx = self.auth_db.begin().await?;
        let user = user_repo::insert_user(
            &tx,
            user_repo::NewUser {
                id: user_id,
                handle: &handle,
                display_name: "Convidado",
                email: None,
                is_guest: true,
            },
        )
        .await
        .map_err(map_registration_error)?;
        tx.commit().await?;

        self.issue_session(user, false).await
    }

    /// Rotates a refresh token. Reusing a consumed token revokes the whole family.
    pub async fn refresh(&self, raw_token: &str) -> Result<RefreshedTokens, AuthError> {
        let digest = digest_opaque_token(raw_token);
        let tx = self.auth_db.begin().await?;

        let token = auth_tokens::find_token_by_hash_for_update(&tx, &digest)
            .await?
            .ok_or(AuthError::InvalidToken)?;

        if TokenKind::from_db(&token.kind)? != TokenKind::Refresh {
            return Err(AuthError::InvalidToken);
        }

        if token.used_at.is_some() {
            auth_tokens::revoke_family(&tx, token.family_id).await?;
            tx.commit().await?;
            return Err(AuthError::InvalidToken);
        }

        let now = Utc::now().fixed_offset();
        if token.expires_at <= now {
            auth_tokens::delete_token(&tx, token.id).await?;
            tx.commit().await?;
            return Err(AuthError::ExpiredToken);
        }

        if !auth_tokens::mark_token_used(&tx, token.id).await? {
            return Err(AuthError::InvalidToken);
        }

        let next = OpaqueToken::generate();
        auth_tokens::insert_token(
            &tx,
            auth_tokens::NewToken {
                id: Uuid::now_v7(),
                user_id: token.user_id,
                kind: TokenKind::Refresh,
                token_hash: next.hash(),
                family_id: token.family_id,
                expires_at: self.refresh_expiry()?,
            },
        )
        .await?;

        tx.commit().await?;

        let access = self.issuer.issue(token.user_id)?;
        Ok(RefreshedTokens {
            access_token: access.token,
            refresh_token: next.value().to_owned(),
        })
    }

    /// Revokes the refresh family. Always succeeds to avoid token enumeration.
    /// Revokes a refresh-token family and, when given, the current access token.
    ///
    /// The access token lives only in the client, so logging out can revoke it
    /// just for the caller's own jti — other devices keep their tokens.
    pub async fn logout(
        &self,
        access_token: Option<&str>,
        raw_token: &str,
    ) -> Result<(), AuthError> {
        if let Some(access) = access_token {
            self.revoke_access(access).await?;
        }

        let digest = digest_opaque_token(raw_token);
        let tx = self.auth_db.begin().await?;

        if let Some(token) = auth_tokens::find_token_by_hash(&tx, &digest).await? {
            auth_tokens::revoke_family(&tx, token.family_id).await?;
        }

        tx.commit().await?;
        Ok(())
    }

    /// Issues a fresh verification link and sends it when e-mail is configured.
    ///
    /// Succeeds quietly when the account is already verified or the message does
    /// not go out, so callers never reveal account state.
    pub async fn request_email_verification(&self, user_id: Uuid) -> Result<(), AuthError> {
        let Some(user) = user_repo::find_user_for_auth_by_id(&self.auth_db, user_id).await? else {
            return Ok(());
        };
        let Some(address) = user.email.clone() else {
            return Ok(());
        };

        let identity = identities::find_identity_for_user(
            &self.auth_db,
            user_id,
            identities::PASSWORD_PROVIDER,
        )
        .await?;
        if identity
            .as_ref()
            .and_then(|row| row.email_verified_at)
            .is_some()
        {
            return Ok(());
        }

        let token = OpaqueToken::generate();
        let tx = self.auth_db.begin().await?;
        auth_tokens::delete_for_user(&tx, user_id, TokenKind::EmailVerify).await?;
        auth_tokens::insert_token(
            &tx,
            auth_tokens::NewToken {
                id: Uuid::now_v7(),
                user_id,
                kind: TokenKind::EmailVerify,
                token_hash: token.hash(),
                family_id: Uuid::now_v7(),
                expires_at: (Utc::now() + Duration::hours(EMAIL_VERIFY_TTL_HOURS)).fixed_offset(),
            },
        )
        .await?;
        tx.commit().await?;

        self.send_verification(&address, token.value()).await;
        Ok(())
    }

    async fn send_verification(&self, to: &str, raw_token: &str) {
        let Some(mailer) = self.mailer.as_ref() else {
            return;
        };

        let app_link = format!("raskol://verify-email?token={raw_token}");
        let web_link = format!(
            "{}/verify-email?token={raw_token}",
            self.link_base.trim_end_matches('/')
        );
        let message = email::verification(to, &app_link, &web_link, EMAIL_VERIFY_TTL_HOURS as u64);

        match mailer.send(message).await {
            Ok(()) => {
                metrics::counter!("raskol_mail_total", "kind" => "verification", "outcome" => "sent")
                    .increment(1);
            }
            Err(err) => {
                metrics::counter!(
                    "raskol_mail_total",
                    "kind" => "verification",
                    "outcome" => "failed"
                )
                .increment(1);
                tracing::warn!(error = %err, "verification e-mail could not be sent");
            }
        }
    }

    /// Issues a verification link for an e-mail, ignoring unknown addresses so
    /// the endpoint cannot be used to enumerate accounts.
    pub async fn request_email_verification_for(&self, email: &str) -> Result<(), AuthError> {
        let Ok(normalized) = normalize_email(email) else {
            return Ok(());
        };

        let Some(identity) = identities::find_password_identity(&self.auth_db, &normalized).await?
        else {
            return Ok(());
        };

        self.request_email_verification(identity.user_id).await
    }

    /// Issues a password-reset link for an e-mail, ignoring unknown addresses.
    pub async fn request_password_reset(&self, email: &str) -> Result<(), AuthError> {
        let Ok(normalized) = normalize_email(email) else {
            return Ok(());
        };

        let Some(identity) = identities::find_password_identity(&self.auth_db, &normalized).await?
        else {
            return Ok(());
        };

        let token = OpaqueToken::generate();
        let tx = self.auth_db.begin().await?;
        auth_tokens::delete_for_user(&tx, identity.user_id, TokenKind::PasswordReset).await?;
        auth_tokens::insert_token(
            &tx,
            auth_tokens::NewToken {
                id: Uuid::now_v7(),
                user_id: identity.user_id,
                kind: TokenKind::PasswordReset,
                token_hash: token.hash(),
                family_id: Uuid::now_v7(),
                expires_at: (Utc::now() + Duration::minutes(PASSWORD_RESET_TTL_MINUTES))
                    .fixed_offset(),
            },
        )
        .await?;
        tx.commit().await?;

        self.send_password_reset(&normalized, token.value()).await;
        Ok(())
    }

    async fn send_password_reset(&self, to: &str, raw_token: &str) {
        let Some(mailer) = self.mailer.as_ref() else {
            return;
        };

        let app_link = format!("raskol://reset-password?token={raw_token}");
        let web_link = format!(
            "{}/reset-password?token={raw_token}",
            self.link_base.trim_end_matches('/')
        );
        let message =
            email::password_reset(to, &app_link, &web_link, PASSWORD_RESET_TTL_MINUTES as u64);

        match mailer.send(message).await {
            Ok(()) => {
                metrics::counter!("raskol_mail_total", "kind" => "password_reset", "outcome" => "sent")
                    .increment(1);
            }
            Err(err) => {
                metrics::counter!(
                    "raskol_mail_total",
                    "kind" => "password_reset",
                    "outcome" => "failed"
                )
                .increment(1);
                tracing::warn!(error = %err, "password reset e-mail could not be sent");
            }
        }
    }

    /// Consumes a reset token, replaces the password and ends every session.
    pub async fn confirm_password_reset(
        &self,
        raw_token: &str,
        new_password: &str,
    ) -> Result<(), AuthError> {
        validate_password(new_password)?;

        let password = new_password.to_owned();
        let passwords = self.passwords.clone();
        let secret_hash = tokio::task::spawn_blocking(move || passwords.hash(&password))
            .await
            .map_err(|err| AuthError::PasswordHash(err.to_string()))??;

        let digest = digest_opaque_token(raw_token);
        let tx = self.auth_db.begin().await?;

        let Some(token) = auth_tokens::find_token_by_hash_for_update(&tx, &digest).await? else {
            return Err(AuthError::InvalidToken);
        };
        if auth_tokens::kind_of(&token)? != TokenKind::PasswordReset || token.used_at.is_some() {
            return Err(AuthError::InvalidToken);
        }
        if token.expires_at < Utc::now().fixed_offset() {
            return Err(AuthError::ExpiredToken);
        }

        let Some(identity) =
            identities::find_identity_for_user(&tx, token.user_id, identities::PASSWORD_PROVIDER)
                .await?
        else {
            return Err(AuthError::InvalidToken);
        };

        auth_tokens::mark_token_used(&tx, token.id).await?;
        identities::update_secret_hash(&tx, identity.id, &secret_hash).await?;
        // A password change ends every refresh chain; access tokens die within
        // their short TTL.
        auth_tokens::delete_for_user(&tx, token.user_id, TokenKind::Refresh).await?;
        tx.commit().await?;

        Ok(())
    }

    /// Consumes a verification token and marks the identity as verified.
    pub async fn verify_email(&self, raw_token: &str) -> Result<(), AuthError> {
        let digest = digest_opaque_token(raw_token);
        let tx = self.auth_db.begin().await?;

        let Some(token) = auth_tokens::find_token_by_hash_for_update(&tx, &digest).await? else {
            return Err(AuthError::InvalidToken);
        };
        if auth_tokens::kind_of(&token)? != TokenKind::EmailVerify || token.used_at.is_some() {
            return Err(AuthError::InvalidToken);
        }
        if token.expires_at < Utc::now().fixed_offset() {
            return Err(AuthError::ExpiredToken);
        }

        auth_tokens::mark_token_used(&tx, token.id).await?;
        if let Some(identity) =
            identities::find_identity_for_user(&tx, token.user_id, identities::PASSWORD_PROVIDER)
                .await?
        {
            identities::mark_email_verified(&tx, identity.id).await?;
        }
        tx.commit().await?;

        Ok(())
    }

    /// Issues a room join token for `user_id`, signed with the access keys.
    pub fn issue_room_token(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        role: &str,
        ttl_secs: u64,
    ) -> Result<String, AuthError> {
        let now = Utc::now().timestamp().max(0) as u64;
        self.issuer
            .issue_room(user_id, room_id, role, now, ttl_secs)
    }

    /// Validates a room join token (`aud=room`).
    pub fn verify_room_token(&self, token: &str) -> Result<crate::RoomClaims, AuthError> {
        self.issuer.verify_room(token)
    }

    /// Validates an access token and returns its claims.
    ///
    /// A token whose `jti` is in the denylist is rejected even before it expires.
    pub async fn verify_access(&self, token: &str) -> Result<AccessClaims, AuthError> {
        let claims = self.issuer.verify(token)?;
        if self.is_revoked(claims.jti).await {
            return Err(AuthError::InvalidToken);
        }
        Ok(claims)
    }

    /// Adds the access token's `jti` to the denylist until it would expire anyway.
    pub async fn revoke_access(&self, token: &str) -> Result<(), AuthError> {
        let claims = self.issuer.verify(token)?;
        let now = Utc::now().timestamp().max(0) as u64;
        let ttl = claims.exp.saturating_sub(now);
        if ttl == 0 {
            return Ok(());
        }

        if let Some(cache) = &self.cache {
            cache.set_ex(&revoked_key(claims.jti), "1", ttl).await?;
        }
        Ok(())
    }

    async fn is_revoked(&self, jti: Uuid) -> bool {
        let Some(cache) = &self.cache else {
            return false;
        };

        match cache.get(&revoked_key(jti)).await {
            Ok(entry) => entry.is_some(),
            Err(_) => {
                // A cache outage must not lock every user out; the token still
                // expires on its own.
                tracing::warn!(%jti, "revocation check failed; treating token as valid");
                false
            }
        }
    }

    /// Loads the private account view for `GET /v1/users/@me`.
    pub async fn self_user(&self, user_id: Uuid) -> Result<(users::Model, bool, bool), AuthError> {
        let user = user_repo::find_user_for_auth_by_id(&self.auth_db, user_id)
            .await?
            .ok_or(AuthError::InvalidToken)?;
        let verified = identities::find_identity_for_user(
            &self.auth_db,
            user_id,
            identities::PASSWORD_PROVIDER,
        )
        .await?
        .and_then(|identity| identity.email_verified_at)
        .is_some();
        let mfa_enabled = self.mfa_enabled(user_id).await?;

        Ok((user, verified, mfa_enabled))
    }

    /// True when a confirmed TOTP factor exists.
    pub async fn mfa_enabled(&self, user_id: Uuid) -> Result<bool, AuthError> {
        Ok(mfa_repo::find_totp(&self.auth_db, user_id)
            .await?
            .and_then(|factor| factor.confirmed_at)
            .is_some())
    }

    /// Starts TOTP enrollment, replacing any unconfirmed factor.
    pub async fn enroll_totp(&self, user_id: Uuid) -> Result<TotpEnrollment, AuthError> {
        let mfa = self.mfa.as_ref().ok_or(AuthError::MfaNotConfigured)?;

        if let Some(factor) = mfa_repo::find_totp(&self.auth_db, user_id).await?
            && factor.confirmed_at.is_some()
        {
            return Err(AuthError::Conflict("MFA already enabled".to_owned()));
        }

        let user = user_repo::find_user_for_auth_by_id(&self.auth_db, user_id)
            .await?
            .ok_or(AuthError::InvalidToken)?;
        let secret = generate_totp_secret();
        let encrypted = mfa.encrypt_secret(&secret)?;

        let tx = self.auth_db.begin().await?;
        mfa_repo::replace_pending_totp(
            &tx,
            user_id,
            &encrypted.ciphertext,
            &encrypted.nonce,
            mfa.key_id(),
        )
        .await?;
        mfa_repo::delete_recovery_codes(&tx, user_id).await?;
        tx.commit().await?;

        let (secret, otpauth_url) = mfa.provisioning(&secret, &user.handle)?;
        Ok(TotpEnrollment {
            secret,
            otpauth_url,
        })
    }

    /// Confirms a pending TOTP factor and returns recovery codes once.
    pub async fn confirm_totp(&self, user_id: Uuid, code: &str) -> Result<Vec<String>, AuthError> {
        let mfa = self.mfa.as_ref().ok_or(AuthError::MfaNotConfigured)?;
        let factor = mfa_repo::find_totp(&self.auth_db, user_id)
            .await?
            .ok_or(AuthError::MfaNotEnabled)?;
        if factor.confirmed_at.is_some() {
            return Err(AuthError::Conflict("MFA already enabled".to_owned()));
        }

        let user = user_repo::find_user_for_auth_by_id(&self.auth_db, user_id)
            .await?
            .ok_or(AuthError::InvalidToken)?;
        let secret = mfa.decrypt_secret(&factor.secret_nonce, &factor.secret_ciphertext)?;
        if !mfa.verify_totp(&secret, &user.handle, code)? {
            return Err(AuthError::MfaInvalid);
        }

        let codes = generate_recovery_codes();
        let hashes: Vec<Vec<u8>> = codes.iter().map(|(_, hash)| hash.clone()).collect();

        let tx = self.auth_db.begin().await?;
        if !mfa_repo::confirm(&tx, factor.id).await? {
            return Err(AuthError::MfaNotEnabled);
        }
        mfa_repo::replace_recovery_codes(&tx, user_id, &hashes).await?;
        tx.commit().await?;

        Ok(codes.into_iter().map(|(code, _)| code).collect())
    }

    /// Verifies an MFA challenge and issues a session.
    pub async fn verify_mfa(
        &self,
        challenge_token: &str,
        code: &str,
    ) -> Result<IssuedSession, AuthError> {
        let mfa = self.mfa.as_ref().ok_or(AuthError::MfaNotConfigured)?;
        let challenge = mfa
            .load_challenge(challenge_token)
            .await?
            .ok_or(AuthError::ChallengeExpired)?;

        let factor = mfa_repo::find_totp(&self.auth_db, challenge.user_id)
            .await?
            .ok_or(AuthError::MfaNotEnabled)?;
        if factor.confirmed_at.is_none() {
            return Err(AuthError::MfaNotEnabled);
        }

        let user = user_repo::find_user_for_auth_by_id(&self.auth_db, challenge.user_id)
            .await?
            .ok_or(AuthError::InvalidToken)?;
        let secret = mfa.decrypt_secret(&factor.secret_nonce, &factor.secret_ciphertext)?;
        let totp_valid = mfa.verify_totp(&secret, &user.handle, code)?;
        let valid = totp_valid || self.consume_recovery_code(challenge.user_id, code).await?;

        if !valid {
            let attempts = challenge.attempts.saturating_add(1);
            if attempts >= mfa.max_attempts() {
                mfa.delete_challenge(challenge_token).await?;
            } else {
                mfa.save_challenge(
                    challenge_token,
                    &Challenge {
                        attempts,
                        ..challenge
                    },
                )
                .await?;
            }
            return Err(AuthError::MfaInvalid);
        }

        mfa.delete_challenge(challenge_token).await?;
        if totp_valid {
            mfa_repo::touch_last_used(&self.auth_db, factor.id).await?;
        }

        let email_verified = identities::find_identity_for_user(
            &self.auth_db,
            challenge.user_id,
            identities::PASSWORD_PROVIDER,
        )
        .await?
        .and_then(|identity| identity.email_verified_at)
        .is_some();

        self.issue_session(user, email_verified).await
    }

    /// Disables TOTP and deletes recovery codes after re-authentication.
    pub async fn disable_mfa(
        &self,
        user_id: Uuid,
        password: &str,
        code: &str,
    ) -> Result<(), AuthError> {
        self.verify_reauth(user_id, password, code).await?;

        let tx = self.auth_db.begin().await?;
        mfa_repo::delete_factor(&tx, user_id).await?;
        mfa_repo::delete_recovery_codes(&tx, user_id).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Regenerates recovery codes after re-authentication.
    pub async fn regenerate_recovery_codes(
        &self,
        user_id: Uuid,
        password: &str,
        code: &str,
    ) -> Result<Vec<String>, AuthError> {
        self.verify_reauth(user_id, password, code).await?;

        let codes = generate_recovery_codes();
        let hashes: Vec<Vec<u8>> = codes.iter().map(|(_, hash)| hash.clone()).collect();
        let tx = self.auth_db.begin().await?;
        mfa_repo::replace_recovery_codes(&tx, user_id, &hashes).await?;
        tx.commit().await?;
        Ok(codes.into_iter().map(|(code, _)| code).collect())
    }

    async fn verify_reauth(
        &self,
        user_id: Uuid,
        password: &str,
        code: &str,
    ) -> Result<(), AuthError> {
        let identity = identities::find_identity_for_user(
            &self.auth_db,
            user_id,
            identities::PASSWORD_PROVIDER,
        )
        .await?
        .ok_or(AuthError::MfaNotEnabled)?;
        let Some(secret_hash) = identity.secret_hash.clone() else {
            return Err(AuthError::MfaNotEnabled);
        };

        let password = password.to_owned();
        let passwords = self.passwords.clone();
        let valid = tokio::task::spawn_blocking(move || passwords.verify(&password, &secret_hash))
            .await
            .map_err(|error| AuthError::PasswordHash(error.to_string()))??;
        if !valid {
            return Err(AuthError::InvalidCredentials);
        }

        let factor = mfa_repo::find_totp(&self.auth_db, user_id)
            .await?
            .ok_or(AuthError::MfaNotEnabled)?;
        if factor.confirmed_at.is_none() {
            return Err(AuthError::MfaNotEnabled);
        }

        let mfa = self.mfa.as_ref().ok_or(AuthError::MfaNotConfigured)?;
        let user = user_repo::find_user_for_auth_by_id(&self.auth_db, user_id)
            .await?
            .ok_or(AuthError::InvalidToken)?;
        let secret = mfa.decrypt_secret(&factor.secret_nonce, &factor.secret_ciphertext)?;
        let totp_valid = mfa.verify_totp(&secret, &user.handle, code)?;
        if !totp_valid && !self.consume_recovery_code(user_id, code).await? {
            return Err(AuthError::MfaInvalid);
        }
        if totp_valid {
            mfa_repo::touch_last_used(&self.auth_db, factor.id).await?;
        }

        Ok(())
    }

    async fn consume_recovery_code(&self, user_id: Uuid, code: &str) -> Result<bool, AuthError> {
        let hash = hash_recovery_code(code);
        let Some(row) = mfa_repo::find_recovery_code(&self.auth_db, user_id, &hash).await? else {
            return Ok(false);
        };
        if row.used_at.is_some() {
            return Ok(false);
        }
        Ok(mfa_repo::mark_recovery_used(&self.auth_db, user_id, &hash).await?)
    }

    async fn issue_session(
        &self,
        user: users::Model,
        email_verified: bool,
    ) -> Result<IssuedSession, AuthError> {
        let access = self.issuer.issue(user.id)?;
        let refresh = OpaqueToken::generate();

        let tx = self.auth_db.begin().await?;
        auth_tokens::insert_token(
            &tx,
            auth_tokens::NewToken {
                id: Uuid::now_v7(),
                user_id: user.id,
                kind: TokenKind::Refresh,
                token_hash: refresh.hash(),
                family_id: Uuid::now_v7(),
                expires_at: self.refresh_expiry()?,
            },
        )
        .await?;
        tx.commit().await?;

        Ok(IssuedSession {
            user,
            email_verified,
            access_token: access.token,
            refresh_token: refresh.value().to_owned(),
        })
    }

    fn refresh_expiry(&self) -> Result<DateTimeWithTimeZone, AuthError> {
        let ttl = i64::try_from(self.refresh_ttl_secs)
            .map_err(|_| AuthError::InvalidKey("refresh ttl overflow".to_owned()))?;
        Ok((Utc::now() + Duration::seconds(ttl)).fixed_offset())
    }
}

/// Lifetime of an e-mail verification link (spec 001: 24 h, single use).
const EMAIL_VERIFY_TTL_HOURS: i64 = 24;

/// Lifetime of a password-reset link (spec 001: 1 h, single use).
const PASSWORD_RESET_TTL_MINUTES: i64 = 60;

/// Redis key holding a revoked access-token id; the TTL mirrors the token expiry.
fn revoked_key(jti: Uuid) -> String {
    format!("revoked:{jti}")
}

fn normalize_email(raw: &str) -> Result<String, AuthError> {
    let email = raw.trim().to_ascii_lowercase();
    let invalid = email.is_empty()
        || email.len() > EMAIL_MAX_LENGTH
        || email.chars().any(char::is_whitespace)
        || !email.contains('@')
        || email.starts_with('@')
        || email.ends_with('@');

    if invalid {
        return Err(AuthError::InvalidInput("email".to_owned()));
    }

    Ok(email)
}

fn normalize_handle(raw: &str) -> Result<String, AuthError> {
    let handle = raw.trim().to_ascii_lowercase();
    let length = handle.chars().count();
    let valid_chars = handle
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');

    if !(HANDLE_MIN_LENGTH..=HANDLE_MAX_LENGTH).contains(&length) || !valid_chars {
        return Err(AuthError::InvalidInput("handle".to_owned()));
    }

    Ok(handle)
}

fn normalize_display_name(raw: &str) -> Result<String, AuthError> {
    let name = raw.trim();
    let length = name.chars().count();

    if length == 0 || length > DISPLAY_NAME_MAX_LENGTH || name.chars().any(char::is_control) {
        return Err(AuthError::InvalidInput("display_name".to_owned()));
    }

    Ok(name.to_owned())
}

fn validate_password(password: &str) -> Result<(), AuthError> {
    let length = password.chars().count();
    if !(PASSWORD_MIN_LENGTH..=PASSWORD_MAX_LENGTH).contains(&length) {
        return Err(AuthError::InvalidInput("password".to_owned()));
    }
    Ok(())
}

fn map_registration_error(error: StoreError) -> AuthError {
    if let StoreError::Db(err) = &error
        && matches!(err.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
    {
        return AuthError::Conflict("handle or email already in use".to_owned());
    }
    AuthError::Store(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_email_and_handle() {
        assert_eq!(
            normalize_email("  Alice@Example.COM ").expect("email"),
            "alice@example.com"
        );
        assert_eq!(normalize_handle("  Alice_01 ").expect("handle"), "alice_01");
    }

    #[test]
    fn rejects_invalid_credentials_input() {
        assert!(normalize_email("no-at-sign").is_err());
        assert!(normalize_handle("a").is_err());
        assert!(normalize_handle("has space").is_err());
        assert!(validate_password("short").is_err());
        assert!(validate_password(&"x".repeat(PASSWORD_MAX_LENGTH + 1)).is_err());
    }

    #[test]
    fn validates_display_name() {
        assert!(normalize_display_name("  Alice  ").is_ok());
        assert!(normalize_display_name("   ").is_err());
    }
}
