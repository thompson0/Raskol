//! TOTP factors and recovery codes. Every function requires the `raskol_auth` role.

use sea_orm::sea_query::Expr;
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};
use uuid::Uuid;

use crate::StoreError;
use crate::entities::{mfa_factors, recovery_codes};

/// Provider kind for TOTP factors.
pub const TOTP_KIND: &str = "totp";

/// Finds the TOTP factor for a user.
pub async fn find_totp(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
) -> Result<Option<mfa_factors::Model>, StoreError> {
    Ok(mfa_factors::Entity::find()
        .filter(mfa_factors::Column::UserId.eq(user_id))
        .filter(mfa_factors::Column::Kind.eq(TOTP_KIND))
        .one(conn)
        .await?)
}

/// Replaces the user's TOTP factor with a new pending one.
pub async fn replace_pending_totp(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    ciphertext: &[u8],
    nonce: &[u8],
    key_id: &str,
) -> Result<mfa_factors::Model, StoreError> {
    mfa_factors::Entity::delete_many()
        .filter(mfa_factors::Column::UserId.eq(user_id))
        .filter(mfa_factors::Column::Kind.eq(TOTP_KIND))
        .exec(conn)
        .await?;

    let active = mfa_factors::ActiveModel {
        id: Set(Uuid::now_v7()),
        user_id: Set(user_id),
        kind: Set(TOTP_KIND.to_owned()),
        secret_ciphertext: Set(ciphertext.to_vec()),
        secret_nonce: Set(nonce.to_vec()),
        key_id: Set(key_id.to_owned()),
        ..Default::default()
    };

    Ok(active.insert(conn).await?)
}

/// Marks the factor as confirmed.
pub async fn confirm(conn: &impl ConnectionTrait, id: Uuid) -> Result<bool, StoreError> {
    let result = mfa_factors::Entity::update_many()
        .col_expr(mfa_factors::Column::ConfirmedAt, Expr::current_timestamp())
        .filter(mfa_factors::Column::Id.eq(id))
        .exec(conn)
        .await?;
    Ok(result.rows_affected > 0)
}

/// Records a successful TOTP verification.
pub async fn touch_last_used(conn: &impl ConnectionTrait, id: Uuid) -> Result<bool, StoreError> {
    let result = mfa_factors::Entity::update_many()
        .col_expr(mfa_factors::Column::LastUsedAt, Expr::current_timestamp())
        .filter(mfa_factors::Column::Id.eq(id))
        .exec(conn)
        .await?;
    Ok(result.rows_affected > 0)
}

/// Deletes the user's TOTP factor.
pub async fn delete_factor(conn: &impl ConnectionTrait, user_id: Uuid) -> Result<u64, StoreError> {
    let result = mfa_factors::Entity::delete_many()
        .filter(mfa_factors::Column::UserId.eq(user_id))
        .filter(mfa_factors::Column::Kind.eq(TOTP_KIND))
        .exec(conn)
        .await?;
    Ok(result.rows_affected)
}

/// Replaces all recovery codes for a user.
pub async fn replace_recovery_codes(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    hashes: &[Vec<u8>],
) -> Result<(), StoreError> {
    delete_recovery_codes(conn, user_id).await?;

    for hash in hashes {
        let active = recovery_codes::ActiveModel {
            user_id: Set(user_id),
            code_hash: Set(hash.clone()),
            ..Default::default()
        };
        active.insert(conn).await?;
    }

    Ok(())
}

/// Finds a recovery-code row by user and hash.
pub async fn find_recovery_code(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    code_hash: &[u8],
) -> Result<Option<recovery_codes::Model>, StoreError> {
    Ok(
        recovery_codes::Entity::find_by_id((user_id, code_hash.to_vec()))
            .one(conn)
            .await?,
    )
}

/// Marks an unused recovery code as used; returns false when it was already used.
pub async fn mark_recovery_used(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    code_hash: &[u8],
) -> Result<bool, StoreError> {
    let result = recovery_codes::Entity::update_many()
        .col_expr(recovery_codes::Column::UsedAt, Expr::current_timestamp())
        .filter(recovery_codes::Column::UserId.eq(user_id))
        .filter(recovery_codes::Column::CodeHash.eq(code_hash.to_vec()))
        .filter(recovery_codes::Column::UsedAt.is_null())
        .exec(conn)
        .await?;
    Ok(result.rows_affected > 0)
}

/// Deletes all recovery codes for a user.
pub async fn delete_recovery_codes(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
) -> Result<u64, StoreError> {
    let result = recovery_codes::Entity::delete_many()
        .filter(recovery_codes::Column::UserId.eq(user_id))
        .exec(conn)
        .await?;
    Ok(result.rows_affected)
}
