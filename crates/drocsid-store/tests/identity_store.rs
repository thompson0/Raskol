#![allow(clippy::expect_used, clippy::panic)]

//! Integration coverage for the identity repositories.
//!
//! Run against a migrated database:
//!
//! ```bash
//! docker compose up -d --wait postgres
//! DATABASE_URL=postgres://drocsid_migrator:...@127.0.0.1:5432/drocsid \
//!   cargo test -p drocsid-store -- --ignored
//! ```

use chrono::{Duration, Utc};
use drocsid_store::entities::users;
use drocsid_store::repositories::{
    RelationshipKind, TokenKind, auth_tokens, identities, relationships, users as user_repo,
};
use sea_orm::{Database, DatabaseConnection, EntityTrait};
use uuid::Uuid;

async fn connect() -> DatabaseConnection {
    connect_env("DATABASE_URL").await
}

async fn connect_env(key: &str) -> DatabaseConnection {
    let url = std::env::var(key).unwrap_or_else(|_| panic!("{key} must be set"));
    Database::connect(url).await.expect("connect")
}

fn unique_handle() -> String {
    let raw = Uuid::now_v7().simple().to_string();
    // UUIDv7 starts with a timestamp; use the random tail so rapid calls differ.
    format!("test_{}", &raw[20..])
}

#[tokio::test]
#[ignore = "requires DATABASE_URL with identity migrations applied"]
async fn identity_store_round_trip() {
    let db = connect().await;
    let user_id = Uuid::now_v7();
    let handle = unique_handle();
    let email = format!("{handle}@example.test");

    let created = user_repo::insert_user(
        &db,
        user_repo::NewUser {
            id: user_id,
            handle: &handle,
            display_name: "Test User",
            email: Some(&email),
            is_guest: false,
        },
    )
    .await
    .expect("insert user");
    assert_eq!(created.id, user_id);

    let public = user_repo::find_public_user(&db, user_id)
        .await
        .expect("find public user")
        .expect("user exists");
    assert_eq!(public.handle, handle);

    let by_handle = user_repo::find_public_user_by_handle(&db, &handle)
        .await
        .expect("find by handle")
        .expect("user exists");
    assert_eq!(by_handle.id, user_id);

    let for_auth = user_repo::find_user_for_auth_by_email(&db, &email)
        .await
        .expect("find by email")
        .expect("user exists");
    assert_eq!(for_auth.email.as_deref(), Some(email.as_str()));

    let updated = user_repo::update_profile(
        &db,
        user_id,
        user_repo::ProfileUpdate {
            display_name: Some("Updated User"),
            ..Default::default()
        },
    )
    .await
    .expect("update profile")
    .expect("user exists");
    assert_eq!(updated.display_name, "Updated User");

    let identity =
        identities::insert_password_identity(&db, Uuid::now_v7(), user_id, &email, "argon2-hash")
            .await
            .expect("insert identity");
    let found = identities::find_password_identity(&db, &email)
        .await
        .expect("find identity")
        .expect("identity exists");
    assert_eq!(found.id, identity.id);
    assert_eq!(found.secret_hash.as_deref(), Some("argon2-hash"));

    assert!(
        identities::mark_email_verified(&db, identity.id)
            .await
            .expect("mark verified")
    );

    let token_id = Uuid::now_v7();
    let family_id = Uuid::now_v7();
    auth_tokens::insert_token(
        &db,
        auth_tokens::NewToken {
            id: token_id,
            user_id,
            kind: TokenKind::Refresh,
            token_hash: b"digest",
            family_id,
            expires_at: (Utc::now() + Duration::minutes(10)).into(),
        },
    )
    .await
    .expect("insert token");

    let token = auth_tokens::find_token_by_hash(&db, b"digest")
        .await
        .expect("find token")
        .expect("token exists");
    assert_eq!(token.kind, TokenKind::Refresh.as_str());

    assert!(
        auth_tokens::mark_token_used(&db, token_id)
            .await
            .expect("mark used")
    );
    let used = auth_tokens::find_token_by_hash(&db, b"digest")
        .await
        .expect("find used token")
        .expect("token exists");
    assert!(used.used_at.is_some());

    assert_eq!(
        auth_tokens::revoke_family(&db, family_id)
            .await
            .expect("revoke family"),
        1
    );
    assert!(
        auth_tokens::find_token_by_hash(&db, b"digest")
            .await
            .expect("find revoked token")
            .is_none()
    );

    let other_id = Uuid::now_v7();
    let other_handle = unique_handle();
    let other_email = format!("{other_handle}@example.test");
    user_repo::insert_user(
        &db,
        user_repo::NewUser {
            id: other_id,
            handle: &other_handle,
            display_name: "Other User",
            email: Some(&other_email),
            is_guest: false,
        },
    )
    .await
    .expect("insert other user");

    let relationship = relationships::upsert(&db, user_id, other_id, RelationshipKind::Friend)
        .await
        .expect("upsert relationship");
    assert_eq!(relationship.kind, RelationshipKind::Friend.as_str());

    let listed = relationships::list_for_user(&db, user_id)
        .await
        .expect("list relationships");
    assert!(listed.iter().any(|row| row.target_id == other_id));

    let blocked = relationships::upsert(&db, user_id, other_id, RelationshipKind::Blocked)
        .await
        .expect("update relationship");
    assert_eq!(blocked.kind, RelationshipKind::Blocked.as_str());

    assert!(
        relationships::delete(&db, user_id, other_id)
            .await
            .expect("delete relationship")
    );

    users::Entity::delete_by_id(user_id)
        .exec(&db)
        .await
        .expect("cleanup user");
    users::Entity::delete_by_id(other_id)
        .exec(&db)
        .await
        .expect("cleanup other user");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL, DROCSID_APP_DATABASE_URL, and DROCSID_AUTH_DATABASE_URL"]
async fn block_is_invisible_but_enforced() {
    let auth_db = connect_env("DROCSID_AUTH_DATABASE_URL").await;
    let app_db = connect_env("DROCSID_APP_DATABASE_URL").await;
    let migrator_db = connect_env("DATABASE_URL").await;

    let blocker_id = Uuid::now_v7();
    let blocked_id = Uuid::now_v7();
    let blocker_handle = unique_handle();
    let blocked_handle = unique_handle();
    let blocker_email = format!("{blocker_handle}@example.test");
    let blocked_email = format!("{blocked_handle}@example.test");

    for (id, handle, email, name) in [
        (blocker_id, &blocker_handle, &blocker_email, "Blocker"),
        (blocked_id, &blocked_handle, &blocked_email, "Blocked"),
    ] {
        user_repo::insert_user(
            &auth_db,
            user_repo::NewUser {
                id,
                handle,
                display_name: name,
                email: Some(email),
                is_guest: false,
            },
        )
        .await
        .expect("insert user");
    }

    let blocker_tx = drocsid_store::transaction_for_user(&app_db, blocker_id, "store-test")
        .await
        .expect("blocker transaction");
    relationships::upsert(
        &blocker_tx,
        blocker_id,
        blocked_id,
        RelationshipKind::Blocked,
    )
    .await
    .expect("block");
    blocker_tx.commit().await.expect("commit block");

    let blocked_tx = drocsid_store::transaction_for_user(&app_db, blocked_id, "store-test")
        .await
        .expect("blocked transaction");
    let visible = relationships::list_for_user(&blocked_tx, blocked_id)
        .await
        .expect("list");
    assert!(visible.is_empty(), "the blocked side must not see the row");
    assert!(
        relationships::is_blocked_by(&blocked_tx, blocker_id)
            .await
            .expect("is blocked"),
        "the server must still enforce the block"
    );
    blocked_tx.commit().await.expect("commit read");

    users::Entity::delete_by_id(blocker_id)
        .exec(&migrator_db)
        .await
        .expect("cleanup blocker");
    users::Entity::delete_by_id(blocked_id)
        .exec(&migrator_db)
        .await
        .expect("cleanup blocked");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL, DROCSID_APP_DATABASE_URL, and DROCSID_AUTH_DATABASE_URL"]
async fn app_role_reads_public_and_updates_profile() {
    let auth_db = connect_env("DROCSID_AUTH_DATABASE_URL").await;
    let app_db = connect_env("DROCSID_APP_DATABASE_URL").await;
    let migrator_db = connect_env("DATABASE_URL").await;

    let user_id = Uuid::now_v7();
    let other_id = Uuid::now_v7();
    let handle = unique_handle();
    let other_handle = unique_handle();
    let email = format!("{handle}@example.test");
    let other_email = format!("{other_handle}@example.test");

    user_repo::insert_user(
        &auth_db,
        user_repo::NewUser {
            id: user_id,
            handle: &handle,
            display_name: "App User",
            email: Some(&email),
            is_guest: false,
        },
    )
    .await
    .expect("insert user");
    user_repo::insert_user(
        &auth_db,
        user_repo::NewUser {
            id: other_id,
            handle: &other_handle,
            display_name: "Other User",
            email: Some(&other_email),
            is_guest: false,
        },
    )
    .await
    .expect("insert other user");

    let tx = drocsid_store::transaction_for_user(&app_db, user_id, "store-test")
        .await
        .expect("user transaction");

    let public = user_repo::find_public_user(&tx, user_id)
        .await
        .expect("read public user")
        .expect("user exists");
    assert_eq!(public.handle, handle);

    let updated = user_repo::update_profile(
        &tx,
        user_id,
        user_repo::ProfileUpdate {
            display_name: Some("App Updated"),
            ..Default::default()
        },
    )
    .await
    .expect("update profile")
    .expect("user exists");
    assert_eq!(updated.display_name, "App Updated");

    let other = user_repo::find_public_user(&tx, other_id)
        .await
        .expect("read other user")
        .expect("other user exists");
    assert_eq!(other.handle, other_handle);

    let relationship = relationships::upsert(&tx, user_id, other_id, RelationshipKind::Friend)
        .await
        .expect("upsert relationship");
    assert_eq!(relationship.kind, RelationshipKind::Friend.as_str());

    let listed = relationships::list_for_user(&tx, user_id)
        .await
        .expect("list relationships");
    assert!(listed.iter().any(|row| row.target_id == other_id));

    assert!(
        relationships::delete(&tx, user_id, other_id)
            .await
            .expect("delete relationship")
    );

    tx.commit().await.expect("commit");

    users::Entity::delete_by_id(user_id)
        .exec(&migrator_db)
        .await
        .expect("cleanup user");
    users::Entity::delete_by_id(other_id)
        .exec(&migrator_db)
        .await
        .expect("cleanup other user");
}
