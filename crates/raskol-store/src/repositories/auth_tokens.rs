//! Opaque token persistence. Every function here requires the `raskol_auth` role.

use sea_orm::entity::prelude::DateTimeWithTimeZone;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect, Set,
};
use uuid::Uuid;

use crate::StoreError;
use crate::entities::auth_tokens;
use crate::repositories::TokenKind;

/// Fields required to persist a token digest.
#[derive(Debug, Clone, Copy)]
pub struct NewToken<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: TokenKind,
    /// SHA-256 digest; the raw token is never stored.
    pub token_hash: &'a [u8],
    pub family_id: Uuid,
    pub expires_at: DateTimeWithTimeZone,
}

/// Inserts a token digest.
pub async fn insert_token(
    conn: &impl ConnectionTrait,
    new: NewToken<'_>,
) -> Result<auth_tokens::Model, StoreError> {
    let active = auth_tokens::ActiveModel {
        id: Set(new.id),
        user_id: Set(new.user_id),
        kind: Set(new.kind.as_str().to_owned()),
        token_hash: Set(new.token_hash.to_vec()),
        family_id: Set(new.family_id),
        expires_at: Set(new.expires_at),
        ..Default::default()
    };

    Ok(active.insert(conn).await?)
}

/// Looks up a token by its SHA-256 digest.
pub async fn find_token_by_hash(
    conn: &impl ConnectionTrait,
    token_hash: &[u8],
) -> Result<Option<auth_tokens::Model>, StoreError> {
    Ok(auth_tokens::Entity::find()
        .filter(auth_tokens::Column::TokenHash.eq(token_hash.to_vec()))
        .one(conn)
        .await?)
}

/// Looks up and locks a token row for refresh rotation.
pub async fn find_token_by_hash_for_update(
    conn: &impl ConnectionTrait,
    token_hash: &[u8],
) -> Result<Option<auth_tokens::Model>, StoreError> {
    Ok(auth_tokens::Entity::find()
        .filter(auth_tokens::Column::TokenHash.eq(token_hash.to_vec()))
        .lock_exclusive()
        .one(conn)
        .await?)
}

/// Marks a token as used; returns false when the row does not exist.
pub async fn mark_token_used(conn: &impl ConnectionTrait, id: Uuid) -> Result<bool, StoreError> {
    let result = auth_tokens::Entity::update_many()
        .col_expr(auth_tokens::Column::UsedAt, Expr::current_timestamp())
        .filter(auth_tokens::Column::Id.eq(id))
        .exec(conn)
        .await?;

    Ok(result.rows_affected > 0)
}

/// Revokes every token in a family (reuse detection and logout).
pub async fn revoke_family(
    conn: &impl ConnectionTrait,
    family_id: Uuid,
) -> Result<u64, StoreError> {
    let result = auth_tokens::Entity::delete_many()
        .filter(auth_tokens::Column::FamilyId.eq(family_id))
        .exec(conn)
        .await?;

    Ok(result.rows_affected)
}

/// Deletes a single token.
pub async fn delete_token(conn: &impl ConnectionTrait, id: Uuid) -> Result<bool, StoreError> {
    Ok(auth_tokens::Entity::delete_by_id(id)
        .exec(conn)
        .await?
        .rows_affected
        > 0)
}

/// Reads the stored kind back as a typed value.
pub fn kind_of(token: &auth_tokens::Model) -> Result<TokenKind, StoreError> {
    TokenKind::from_db(&token.kind)
}

/// Deletes every token of one kind for a user, so only the newest link works.
pub async fn delete_for_user(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    kind: TokenKind,
) -> Result<u64, StoreError> {
    let result = auth_tokens::Entity::delete_many()
        .filter(auth_tokens::Column::UserId.eq(user_id))
        .filter(auth_tokens::Column::Kind.eq(kind.as_str()))
        .exec(conn)
        .await?;

    Ok(result.rows_affected)
}
