#![allow(clippy::expect_used, clippy::panic)]

//! End-to-end auth service coverage against a migrated database.
//!
//! ```bash
//! DATABASE_URL=postgres://raskol_migrator:...@127.0.0.1:5432/raskol \
//! RASKOL_AUTH_DATABASE_URL=postgres://raskol_auth:...@127.0.0.1:5432/raskol \
//!   cargo test -p raskol-auth -- --ignored
//! ```

use ed25519_dalek::SigningKey;
use ed25519_dalek::pkcs8::EncodePrivateKey;
use raskol_auth::{
    AccessTokenIssuer, AuthError, AuthKeys, AuthService, LoginOutcome, PasswordHasher,
    RegisterInput,
};
use raskol_store::entities::users;
use sea_orm::{Database, DatabaseConnection, EntityTrait};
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
    format!("auth_{}", &raw[20..])
}

#[tokio::test]
#[ignore = "requires DATABASE_URL and RASKOL_AUTH_DATABASE_URL with migrations applied"]
async fn register_login_refresh_reuse_and_logout() {
    let auth_db = connect_env("RASKOL_AUTH_DATABASE_URL").await;
    let migrator_db = connect_env("DATABASE_URL").await;

    let issuer = AccessTokenIssuer::new(test_keys(), "raskol-test", "api", 600).expect("issuer");
    let service = AuthService::new(
        auth_db,
        PasswordHasher::new().expect("hasher"),
        issuer,
        3_600,
    )
    .expect("service");

    let handle = unique_handle();
    let email = format!("{handle}@example.test");
    let password = "correct horse battery staple";

    let user = service
        .register(RegisterInput {
            email: &email,
            handle: &handle,
            password,
            display_name: "Auth Test",
        })
        .await
        .expect("register");
    assert_eq!(user.handle, handle);
    assert_eq!(user.email.as_deref(), Some(email.as_str()));
    assert!(!user.is_guest);

    let duplicate = service
        .register(RegisterInput {
            email: &email,
            handle: &handle,
            password,
            display_name: "Auth Test",
        })
        .await;
    assert!(matches!(duplicate, Err(AuthError::Conflict(_))));

    let bad_login = service.login(&email, "wrong-password").await;
    assert!(matches!(bad_login, Err(AuthError::InvalidCredentials)));

    let outcome = service.login(&email, password).await.expect("login");
    let session = match outcome {
        LoginOutcome::Session(session) => *session,
        LoginOutcome::MfaRequired { .. } => panic!("unexpected MFA challenge"),
    };
    assert_eq!(session.user.id, user.id);
    assert!(!session.email_verified);

    let (me, verified, mfa_enabled) = service.self_user(session.user.id).await.expect("self user");
    assert_eq!(me.id, user.id);
    assert!(!verified);
    assert!(!mfa_enabled);

    let claims = service
        .verify_access(&session.access_token)
        .await
        .expect("verify access");
    assert_eq!(claims.sub, user.id);

    let rotated = service
        .refresh(&session.refresh_token)
        .await
        .expect("refresh");
    assert_ne!(rotated.refresh_token, session.refresh_token);

    // Reusing the consumed token revokes the whole family, including the rotated token.
    assert!(matches!(
        service.refresh(&session.refresh_token).await,
        Err(AuthError::InvalidToken)
    ));
    assert!(matches!(
        service.refresh(&rotated.refresh_token).await,
        Err(AuthError::InvalidToken)
    ));

    let guest = service.guest("device-1").await.expect("guest");
    assert!(guest.user.is_guest);
    assert!(guest.user.email.is_none());
    assert!(!guest.email_verified);

    service
        .logout(None, &guest.refresh_token)
        .await
        .expect("logout guest");
    assert!(matches!(
        service.refresh(&guest.refresh_token).await,
        Err(AuthError::InvalidToken)
    ));

    users::Entity::delete_by_id(user.id)
        .exec(&migrator_db)
        .await
        .expect("cleanup user");
    users::Entity::delete_by_id(guest.user.id)
        .exec(&migrator_db)
        .await
        .expect("cleanup guest");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL, RASKOL_AUTH_DATABASE_URL and REDIS_URL"]
async fn logout_revokes_the_access_token_before_it_expires() {
    let auth_db = connect_env("RASKOL_AUTH_DATABASE_URL").await;
    let redis_url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");
    let cache = raskol_cache::CacheClient::connect(&redis_url)
        .await
        .expect("redis");

    let issuer = AccessTokenIssuer::new(test_keys(), "raskol-test", "api", 600).expect("issuer");
    let service = AuthService::new(
        auth_db,
        PasswordHasher::new().expect("hasher"),
        issuer,
        3_600,
    )
    .expect("service")
    .with_cache(cache);

    let handle = unique_handle();
    let email = format!("{handle}@example.test");
    let password = "correct horse battery staple";

    service
        .register(RegisterInput {
            email: &email,
            handle: &handle,
            password,
            display_name: "Revocation Test",
        })
        .await
        .expect("register");

    let LoginOutcome::Session(session) = service.login(&email, password).await.expect("login")
    else {
        panic!("login must return a session");
    };

    service
        .verify_access(&session.access_token)
        .await
        .expect("token is valid before logout");

    service
        .logout(Some(&session.access_token), &session.refresh_token)
        .await
        .expect("logout");

    let after_logout = service.verify_access(&session.access_token).await;
    assert!(matches!(after_logout, Err(AuthError::InvalidToken)));
    assert!(service.refresh(&session.refresh_token).await.is_err());
}
