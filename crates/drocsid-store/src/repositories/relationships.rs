//! Relationship persistence and typed kind conversion.
//!
//! These functions require `drocsid_app` inside a transaction bound to the acting user.

use sea_orm::sea_query::OnConflict;
use sea_orm::{ColumnTrait, ConnectionTrait, DbErr, EntityTrait, ExprTrait, QueryFilter, Set};
use uuid::Uuid;

use crate::StoreError;
use crate::entities::relationships;
use crate::repositories::RelationshipKind;

/// Lists every relationship visible to the user (RLS also filters the rows).
pub async fn list_for_user(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
) -> Result<Vec<relationships::Model>, StoreError> {
    Ok(relationships::Entity::find()
        .filter(
            relationships::Column::UserId
                .eq(user_id)
                .or(relationships::Column::TargetId.eq(user_id)),
        )
        .all(conn)
        .await?)
}

/// Inserts or updates the relationship row for `user_id -> target_id`.
pub async fn upsert(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    target_id: Uuid,
    kind: RelationshipKind,
) -> Result<relationships::Model, StoreError> {
    let active = relationships::ActiveModel {
        user_id: Set(user_id),
        target_id: Set(target_id),
        kind: Set(kind.as_str().to_owned()),
        ..Default::default()
    };

    relationships::Entity::insert(active)
        .on_conflict(
            OnConflict::columns([
                relationships::Column::UserId,
                relationships::Column::TargetId,
            ])
            .update_column(relationships::Column::Kind)
            .to_owned(),
        )
        .exec(conn)
        .await?;

    relationships::Entity::find_by_id((user_id, target_id))
        .one(conn)
        .await?
        .ok_or_else(|| StoreError::Db(DbErr::RecordNotInserted))
}

/// Deletes the relationship row for `user_id -> target_id`.
pub async fn delete(
    conn: &impl ConnectionTrait,
    user_id: Uuid,
    target_id: Uuid,
) -> Result<bool, StoreError> {
    let result = relationships::Entity::delete_many()
        .filter(relationships::Column::UserId.eq(user_id))
        .filter(relationships::Column::TargetId.eq(target_id))
        .exec(conn)
        .await?;

    Ok(result.rows_affected > 0)
}

/// Reads the stored kind back as a typed value.
pub fn kind_of(relationship: &relationships::Model) -> Result<RelationshipKind, StoreError> {
    RelationshipKind::from_db(&relationship.kind)
}
