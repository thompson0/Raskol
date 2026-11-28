//! TOTP, encrypted secret storage, recovery codes, and login challenges.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use raskol_cache::CacheClient;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use totp_rs::{Algorithm, Builder, Secret, Totp};
use uuid::Uuid;

use crate::{AuthError, OpaqueToken, digest_opaque_token};

const TOTP_DIGITS: u8 = 6;
const TOTP_STEP_SECS: u64 = 30;
const TOTP_SKEW: u16 = 1;
const SECRET_BYTES: usize = 20;
const RECOVERY_CODE_BYTES: usize = 5;
const RECOVERY_CODE_COUNT: usize = 10;
const CHALLENGE_PREFIX: &str = "mfa:challenge:";

/// Encrypted TOTP secret and its nonce.
pub struct EncryptedSecret {
    pub ciphertext: Vec<u8>,
    pub nonce: Vec<u8>,
}

/// AES-256-GCM wrapper for TOTP secrets.
#[derive(Clone)]
pub struct MfaCipher {
    cipher: Aes256Gcm,
    key_id: String,
}

impl MfaCipher {
    /// Builds the cipher from a 32-byte key.
    pub fn new(key: [u8; 32], key_id: String) -> Result<Self, AuthError> {
        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|error| AuthError::InvalidKey(error.to_string()))?;
        Ok(Self { cipher, key_id })
    }

    /// Key identifier stored alongside the factor.
    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// Encrypts a secret with a fresh nonce.
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<EncryptedSecret, AuthError> {
        let nonce: [u8; 12] = rand::random();
        let nonce_ref = Nonce::try_from(nonce.as_slice())
            .map_err(|_| AuthError::InvalidKey("invalid nonce".to_owned()))?;
        let ciphertext = self
            .cipher
            .encrypt(&nonce_ref, plaintext)
            .map_err(|_| AuthError::InvalidKey("failed to encrypt secret".to_owned()))?;
        Ok(EncryptedSecret {
            ciphertext,
            nonce: nonce.to_vec(),
        })
    }

    /// Decrypts a stored secret.
    pub fn decrypt(&self, nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, AuthError> {
        let nonce_ref = Nonce::try_from(nonce).map_err(|_| AuthError::MfaInvalid)?;
        self.cipher
            .decrypt(&nonce_ref, ciphertext)
            .map_err(|_| AuthError::MfaInvalid)
    }
}

/// Challenge stored in Redis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Challenge {
    pub user_id: Uuid,
    pub attempts: u32,
}

/// Runtime configuration for MFA flows.
#[derive(Clone)]
pub struct MfaRuntime {
    cipher: MfaCipher,
    cache: CacheClient,
    issuer: String,
    challenge_ttl_secs: u64,
    max_attempts: u32,
}

impl MfaRuntime {
    /// Builds the runtime; callers supply the key and Redis client.
    pub fn new(
        cache: CacheClient,
        key: [u8; 32],
        key_id: String,
        issuer: String,
        challenge_ttl_secs: u64,
        max_attempts: u32,
    ) -> Result<Self, AuthError> {
        if challenge_ttl_secs == 0 || max_attempts == 0 || issuer.trim().is_empty() {
            return Err(AuthError::InvalidKey(
                "invalid MFA runtime configuration".to_owned(),
            ));
        }

        Ok(Self {
            cipher: MfaCipher::new(key, key_id)?,
            cache,
            issuer,
            challenge_ttl_secs,
            max_attempts,
        })
    }

    /// Builds the runtime from a base64-encoded 32-byte key.
    pub fn from_base64_key(
        cache: CacheClient,
        key: &str,
        key_id: String,
        issuer: String,
        challenge_ttl_secs: u64,
        max_attempts: u32,
    ) -> Result<Self, AuthError> {
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(key.trim())
            .map_err(|_| AuthError::InvalidKey("invalid MFA key base64".to_owned()))?;
        let key: [u8; 32] = decoded
            .try_into()
            .map_err(|_| AuthError::InvalidKey("MFA key must be 32 bytes".to_owned()))?;
        Self::new(cache, key, key_id, issuer, challenge_ttl_secs, max_attempts)
    }

    /// Encrypts a TOTP secret.
    pub fn encrypt_secret(&self, secret: &[u8]) -> Result<EncryptedSecret, AuthError> {
        self.cipher.encrypt(secret)
    }

    /// Decrypts a TOTP secret.
    pub fn decrypt_secret(&self, nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, AuthError> {
        self.cipher.decrypt(nonce, ciphertext)
    }

    /// Key identifier saved with a factor.
    pub fn key_id(&self) -> &str {
        self.cipher.key_id()
    }

    /// Builds the TOTP URL for an authenticator app.
    pub fn provisioning(
        &self,
        secret: &[u8],
        account_name: &str,
    ) -> Result<(String, String), AuthError> {
        provisioning(&self.issuer, secret, account_name)
    }

    /// Verifies a TOTP code with the configured skew.
    pub fn verify_totp(
        &self,
        secret: &[u8],
        account_name: &str,
        code: &str,
    ) -> Result<bool, AuthError> {
        verify_totp(&self.issuer, secret, account_name, code)
    }

    /// Creates a challenge token and stores its digest in Redis.
    pub async fn create_challenge(&self, user_id: Uuid) -> Result<(String, u64), AuthError> {
        let token = OpaqueToken::generate();
        let challenge = Challenge {
            user_id,
            attempts: 0,
        };
        self.save_challenge(token.value(), &challenge).await?;
        Ok((token.value().to_owned(), self.challenge_ttl_secs))
    }

    /// Loads a challenge; `None` means missing or expired.
    pub async fn load_challenge(&self, token: &str) -> Result<Option<Challenge>, AuthError> {
        let key = challenge_key(token);
        let Some(payload) = self
            .cache
            .get(&key)
            .await
            .map_err(|error| AuthError::PasswordHash(error.to_string()))?
        else {
            return Ok(None);
        };
        serde_json::from_str(&payload)
            .map(Some)
            .map_err(|error| AuthError::PasswordHash(error.to_string()))
    }

    /// Saves the challenge with the configured TTL.
    pub async fn save_challenge(
        &self,
        token: &str,
        challenge: &Challenge,
    ) -> Result<(), AuthError> {
        let payload = serde_json::to_string(challenge)
            .map_err(|error| AuthError::PasswordHash(error.to_string()))?;
        self.cache
            .set_ex(&challenge_key(token), &payload, self.challenge_ttl_secs)
            .await
            .map_err(|error| AuthError::PasswordHash(error.to_string()))
    }

    /// Deletes a challenge.
    pub async fn delete_challenge(&self, token: &str) -> Result<(), AuthError> {
        self.cache
            .del(&challenge_key(token))
            .await
            .map_err(|error| AuthError::PasswordHash(error.to_string()))
    }

    /// Maximum attempts allowed for a challenge.
    pub fn max_attempts(&self) -> u32 {
        self.max_attempts
    }
}

/// Builds the TOTP URL for an authenticator app.
pub fn provisioning(
    issuer: &str,
    secret: &[u8],
    account_name: &str,
) -> Result<(String, String), AuthError> {
    let totp = build_totp(issuer, secret, account_name)?;
    let encoded = Secret::new(secret.to_vec().into_boxed_slice()).to_base32();
    let url = totp
        .to_url()
        .map_err(|error| AuthError::InvalidKey(error.to_string()))?;
    Ok((encoded, url))
}

/// Verifies a TOTP code with the configured skew.
pub fn verify_totp(
    issuer: &str,
    secret: &[u8],
    account_name: &str,
    code: &str,
) -> Result<bool, AuthError> {
    let totp = build_totp(issuer, secret, account_name)?;
    Ok(totp.check_current(code.trim()).is_some())
}

fn build_totp(issuer: &str, secret: &[u8], account_name: &str) -> Result<Totp, AuthError> {
    Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_digits(TOTP_DIGITS)
        .with_skew(TOTP_SKEW)
        .with_step_duration(TOTP_STEP_SECS)
        .with_secret(Secret::new(secret.to_vec().into_boxed_slice()))
        .with_account_name(account_name)
        .with_issuer(Some(issuer.to_owned()))
        .build()
        .map_err(|error| AuthError::InvalidKey(error.to_string()))
}

/// Generates a TOTP secret.
pub fn generate_totp_secret() -> [u8; SECRET_BYTES] {
    rand::random()
}

/// Generates recovery codes and their digests.
pub fn generate_recovery_codes() -> Vec<(String, Vec<u8>)> {
    (0..RECOVERY_CODE_COUNT)
        .map(|_| {
            let bytes: [u8; RECOVERY_CODE_BYTES] = rand::random();
            let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            let code = format!("{}-{}", &digits[..5], &digits[5..]);
            let hash = hash_recovery_code(&code);
            (code, hash)
        })
        .collect()
}

/// Normalizes user input before hashing a recovery code.
pub fn normalize_recovery_code(raw: &str) -> String {
    raw.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// SHA-256 digest of a normalized recovery code.
pub fn hash_recovery_code(raw: &str) -> Vec<u8> {
    Sha256::digest(normalize_recovery_code(raw).as_bytes()).to_vec()
}

fn challenge_key(token: &str) -> String {
    format!(
        "{CHALLENGE_PREFIX}{}",
        URL_SAFE_NO_PAD.encode(digest_opaque_token(token))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cipher_round_trips_and_rejects_wrong_nonce() {
        let cipher = MfaCipher::new([7u8; 32], "v1".to_owned()).expect("cipher");
        let encrypted = cipher.encrypt(b"super-secret").expect("encrypt");
        assert_eq!(
            cipher
                .decrypt(&encrypted.nonce, &encrypted.ciphertext)
                .expect("decrypt"),
            b"super-secret"
        );

        let mut wrong_nonce = encrypted.nonce.clone();
        wrong_nonce[0] ^= 0xff;
        assert!(cipher.decrypt(&wrong_nonce, &encrypted.ciphertext).is_err());
    }

    #[test]
    fn totp_round_trips() {
        let secret = generate_totp_secret();
        let (encoded, url) = provisioning("Raskol", &secret, "alice").expect("provisioning");
        assert!(url.starts_with("otpauth://totp/Raskol:alice?"));
        assert!(!encoded.is_empty());

        let totp = build_totp("Raskol", &secret, "alice").expect("totp");
        let code = totp.generate_current().to_string();
        assert!(verify_totp("Raskol", &secret, "alice", &code).expect("verify"));
        assert!(!verify_totp("Raskol", &secret, "alice", "000000").expect("verify"));
    }

    #[test]
    fn recovery_codes_are_unique_and_hash_stable() {
        let codes = generate_recovery_codes();
        assert_eq!(codes.len(), RECOVERY_CODE_COUNT);
        let mut hashes = std::collections::HashSet::new();
        for (code, hash) in &codes {
            assert!(hashes.insert(hash.clone()));
            assert_eq!(hash, &hash_recovery_code(code));
            assert_eq!(hash_recovery_code(&code.to_ascii_uppercase()), *hash);
        }
    }
}
