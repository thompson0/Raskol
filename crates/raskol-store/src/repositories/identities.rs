//! Credential identities. Every function here requires the `raskol_auth` role.

use sea_orm::sea_query::Expr;
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};
use uuid::Uuid;

use crate::StoreError;
use crate::entities::identities;

/// Provider identifier for e-mail + password accounts.
pub const PASSWORD_PROVIDER: &str = "password";

/// Creates the password identity for an account.
pub async fn insert_password_identity(
    conn: &impl ConnectionTrait,
    id: Uuid,
    user_id: Uuid,
    email: &str,
    secret_hash: &str,
) -> Result<identities::Model, StoreError> {
    let active = identities::ActiveModel {
        id: Set(id),
        user_id: Set(user_id),
        provider: Set(PASSWORD_PROVIDER.to_owned()),
        subject: Set(email.to_owned()),
        secret_hash: Set(Some(secret_hash.to_owned())),
        ..Default::default()
    };

    Ok(active.insert(conn).await?)
}

/// Finds the password identity by its normalized e-mail subject.
pub async fn find_password_identity(
    conn: &impl ConnectionTrait,
    email: &str,
) -> Result<Option<identities::Model>, StoreError> {
    Ok(identities::Entity::find()
        .filter(identities::Column::Provider.eq(PASSWORD_PROVIDER))
        .filter(identities::Column::Subject.eq(email))
        .one(conn)
        .await?)
}

/// Finds one identity for a user and provider (for example, to check verification).
pub async fn find_identity_for_user(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    provider: &str,
) -> Result<Option<identities::Model>, StoreError> {
    Ok(identities::Entity::find()
        .filter(identities::Column::UserId.eq(user_id))
        .filter(identities::Column::Provider.eq(provider))
        .one(conn)
        .await?)
}

/// Marks the identity e-mail as verified.
pub async fn mark_email_verified(
    conn: &impl ConnectionTrait,
    id: Uuid,
) -> Result<bool, StoreError> {
    let result = identities::Entity::update_many()
        .col_expr(
            identities::Column::EmailVerifiedAt,
            Expr::current_timestamp(),
        )
        .filter(identities::Column::Id.eq(id))
        .exec(conn)
        .await?;

    Ok(result.rows_affected > 0)
}

/// Replaces the password hash of an identity.
pub async fn update_secret_hash(
    conn: &impl ConnectionTrait,
    id: Uuid,
    secret_hash: &str,
) -> Result<bool, StoreError> {
    let result = identities::Entity::update_many()
        .col_expr(
            identities::Column::SecretHash,
            Expr::value(secret_hash.to_owned()),
        )
        .filter(identities::Column::Id.eq(id))
        .exec(conn)
        .await?;

    Ok(result.rows_affected > 0)
}
