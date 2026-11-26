//! Argon2id password hashing with the OWASP parameters fixed by the identity spec.

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher as _, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};

use crate::AuthError;

/// OWASP-recommended Argon2id memory cost (19 MiB).
const MEMORY_KIB: u32 = 19_456;
/// OWASP-recommended Argon2id iterations.
const ITERATIONS: u32 = 2;
/// OWASP-recommended Argon2id parallelism.
const PARALLELISM: u32 = 1;
/// Output length of the derived key.
const OUTPUT_LEN: usize = 32;

/// Argon2id hasher configured with the project's password policy.
#[derive(Clone)]
pub struct PasswordHasher {
    argon2: Argon2<'static>,
}

impl PasswordHasher {
    /// Builds the hasher with the fixed OWASP parameters.
    pub fn new() -> Result<Self, AuthError> {
        let params = Params::new(MEMORY_KIB, ITERATIONS, PARALLELISM, Some(OUTPUT_LEN))
            .map_err(|err| AuthError::PasswordHash(format!("invalid argon2 params: {err}")))?;

        Ok(Self {
            argon2: Argon2::new(Algorithm::Argon2id, Version::V0x13, params),
        })
    }

    /// Hashes a password into a PHC string with a fresh random salt.
    pub fn hash(&self, password: &str) -> Result<String, AuthError> {
        self.argon2
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
            .map_err(|err| AuthError::PasswordHash(err.to_string()))
    }

    /// Verifies a password against a stored PHC string in constant time.
    ///
    /// Returns `Ok(false)` for a plain mismatch and `Err` only when the stored hash is invalid.
    pub fn verify(&self, password: &str, phc_hash: &str) -> Result<bool, AuthError> {
        let parsed =
            PasswordHash::new(phc_hash).map_err(|err| AuthError::PasswordHash(err.to_string()))?;

        match self.argon2.verify_password(password.as_bytes(), &parsed) {
            Ok(()) => Ok(true),
            Err(argon2::password_hash::Error::PasswordInvalid) => Ok(false),
            Err(err) => Err(AuthError::PasswordHash(err.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_a_password() {
        let hasher = PasswordHasher::new().expect("hasher");
        let hash = hasher.hash("correct horse battery staple").expect("hash");

        assert!(
            hasher
                .verify("correct horse battery staple", &hash)
                .expect("verify")
        );
        assert!(!hasher.verify("wrong password", &hash).expect("verify"));
    }

    #[test]
    fn rejects_a_malformed_hash() {
        let hasher = PasswordHasher::new().expect("hasher");
        assert!(hasher.verify("any", "not-a-phc-string").is_err());
    }
}
