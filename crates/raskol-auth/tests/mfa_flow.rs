#![allow(clippy::expect_used, clippy::panic)]

//! End-to-end TOTP MFA coverage against Postgres + Redis.
//!
//! ```bash
//! DATABASE_URL=postgres://raskol_migrator:...@127.0.0.1:5432/raskol \
//! RASKOL_AUTH_DATABASE_URL=postgres://raskol_auth:...@127.0.0.1:5432/raskol \
//! REDIS_URL=redis://127.0.0.1:6379 \
//!   cargo test -p raskol-auth -- --ignored
//! ```

use ed25519_dalek::SigningKey;
use ed25519_dalek::pkcs8::EncodePrivateKey;
use raskol_auth::{
    AccessTokenIssuer, AuthError, AuthKeys, AuthService, LoginOutcome, MfaRuntime, PasswordHasher,
    RegisterInput,
};
use raskol_cache::CacheClient;
use raskol_store::entities::users;
use sea_orm::{Database, DatabaseConnection, EntityTrait};
use totp_rs::{Algorithm, Builder, Secret};
use uuid::Uuid;

async fn connect_env(key: &str) -> DatabaseConnection {
    let url = std::env::var(key).unwrap_or_else(|_| panic!("{key} must be set"));
    Database::connect(url).await.expect("connect")
}

fn test_keys() -> AuthKeys {
    let seed: [u8; 32] = rand::random();
    let signing = SigningKey::from_bytes(&seed);
    let private = signing
        .to_pkcs8_der()
        .expect("encode private key")
        .as_bytes()
        .to_vec();
    AuthKeys::from_der(&private, &signing.verifying_key().to_bytes(), None).expect("keys")
}

fn unique_handle() -> String {
    let raw = Uuid::now_v7().simple().to_string();
    format!("mfa_{}", &raw[20..])
}

fn code_for(secret: &str, handle: &str) -> String {
    Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_secret(Secret::try_from_base32(secret).expect("secret"))
        .with_account_name(handle)
        .with_issuer(Some("Raskol"))
        .build()
        .expect("totp")
        .generate_current()
        .to_string()
}

#[tokio::test]
#[ignore = "requires DATABASE_URL, RASKOL_AUTH_DATABASE_URL, and REDIS_URL"]
async fn totp_enroll_login_recovery_and_disable() {
    let auth_db = connect_env("RASKOL_AUTH_DATABASE_URL").await;
    let migrator_db = connect_env("DATABASE_URL").await;
    let redis_url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");
    let cache = CacheClient::connect(&redis_url).await.expect("redis");

    let issuer = AccessTokenIssuer::new(test_keys(), "raskol-test", "api", 600).expect("issuer");
    let mfa = MfaRuntime::new(
        cache,
        [9u8; 32],
        "test".to_owned(),
        "Raskol".to_owned(),
        300,
        5,
    )
    .expect("mfa");
    let service = AuthService::new(
        auth_db,
        PasswordHasher::new().expect("hasher"),
        issuer,
        3_600,
    )
    .expect("service")
    .with_mfa(mfa);

    let handle = unique_handle();
    let email = format!("{handle}@example.test");
    let password = "correct horse battery staple";

    let user = service
        .register(RegisterInput {
            email: &email,
            handle: &handle,
            password,
            display_name: "MFA Test",
        })
        .await
        .expect("register");

    let enrollment = service.enroll_totp(user.id).await.expect("enroll");
    assert!(enrollment.otpauth_url.starts_with("otpauth://totp/"));
    let codes = service
        .confirm_totp(user.id, &code_for(&enrollment.secret, &handle))
        .await
        .expect("confirm");
    assert_eq!(codes.len(), 10);
    assert!(service.mfa_enabled(user.id).await.expect("enabled"));

    let login = service.login(&email, password).await.expect("login");
    let challenge = match login {
        LoginOutcome::MfaRequired {
            challenge_token, ..
        } => challenge_token,
        LoginOutcome::Session(_) => panic!("expected MFA challenge"),
    };
    let session = service
        .verify_mfa(&challenge, &code_for(&enrollment.secret, &handle))
        .await
        .expect("verify");
    assert_eq!(session.user.id, user.id);

    let login = service.login(&email, password).await.expect("login");
    let challenge = match login {
        LoginOutcome::MfaRequired {
            challenge_token, ..
        } => challenge_token,
        LoginOutcome::Session(_) => panic!("expected MFA challenge"),
    };
    let refreshed = service
        .verify_mfa(&challenge, &codes[0])
        .await
        .expect("recovery code");
    assert_eq!(refreshed.user.id, user.id);

    let login = service.login(&email, password).await.expect("login");
    let challenge = match login {
        LoginOutcome::MfaRequired {
            challenge_token, ..
        } => challenge_token,
        LoginOutcome::Session(_) => panic!("expected MFA challenge"),
    };
    assert!(matches!(
        service.verify_mfa(&challenge, &codes[0]).await,
        Err(AuthError::MfaInvalid)
    ));

    service
        .disable_mfa(user.id, password, &code_for(&enrollment.secret, &handle))
        .await
        .expect("disable");
    assert!(!service.mfa_enabled(user.id).await.expect("disabled"));

    let outcome = service.login(&email, password).await.expect("login");
    assert!(matches!(outcome, LoginOutcome::Session(_)));

    users::Entity::delete_by_id(user.id)
        .exec(&migrator_db)
        .await
        .expect("cleanup");
}
