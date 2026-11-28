//! User repository.
//!
//! Writes and e-mail lookups must run on the `drocsid_auth` pool. Public reads and profile
//! updates run on `drocsid_app` inside a transaction bound to the user, because the app role
//! has no column grant for `email` and `SELECT *` would fail.

use sea_orm::entity::prelude::DateTimeWithTimeZone;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, FromQueryResult, QueryFilter,
    QuerySelect, Set,
};
use uuid::Uuid;

use crate::StoreError;
use crate::entities::users;

/// Public user projection; never includes `email`.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct PublicUser {
    pub id: Uuid,
    pub handle: String,
    pub display_name: String,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub is_guest: bool,
    pub created_at: DateTimeWithTimeZone,
    pub anonymized_at: Option<DateTimeWithTimeZone>,
}

/// Fields required to create an account.
#[derive(Debug, Clone, Copy)]
pub struct NewUser<'a> {
    pub id: Uuid,
    pub handle: &'a str,
    pub display_name: &'a str,
    pub email: Option<&'a str>,
    pub is_guest: bool,
}

/// Profile fields that can be changed by the owner; `None` keeps the current value.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProfileUpdate<'a> {
    pub display_name: Option<&'a str>,
    pub bio: Option<&'a str>,
    pub avatar_url: Option<&'a str>,
    pub banner_url: Option<&'a str>,
}

/// Inserts an account. Requires the `drocsid_auth` role.
pub async fn insert_user(
    conn: &impl ConnectionTrait,
    new: NewUser<'_>,
) -> Result<users::Model, StoreError> {
    let active = users::ActiveModel {
        id: Set(new.id),
        handle: Set(new.handle.to_owned()),
        display_name: Set(new.display_name.to_owned()),
        email: Set(new.email.map(str::to_owned)),
        is_guest: Set(new.is_guest),
        ..Default::default()
    };

    Ok(active.insert(conn).await?)
}

/// Reads a public user by ID. Requires the `drocsid_app` role.
pub async fn find_public_user(
    conn: &impl ConnectionTrait,
    id: Uuid,
) -> Result<Option<PublicUser>, StoreError> {
    Ok(public_query()
        .filter(users::Column::Id.eq(id))
        .into_model::<PublicUser>()
        .one(conn)
        .await?)
}

/// Reads a public user by normalized handle. Requires the `drocsid_app` role.
pub async fn find_public_user_by_handle(
    conn: &impl ConnectionTrait,
    handle: &str,
) -> Result<Option<PublicUser>, StoreError> {
    Ok(public_query()
        .filter(users::Column::Handle.eq(handle))
        .into_model::<PublicUser>()
        .one(conn)
        .await?)
}

/// Compact public summaries for relationship lists.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct UserSummaryRow {
    pub id: Uuid,
    pub handle: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub is_guest: bool,
}

/// Loads public summaries for the given user IDs.
pub async fn find_summaries(
    conn: &impl ConnectionTrait,
    ids: &[Uuid],
) -> Result<Vec<UserSummaryRow>, StoreError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    Ok(users::Entity::find()
        .select_only()
        .columns([
            users::Column::Id,
            users::Column::Handle,
            users::Column::DisplayName,
            users::Column::AvatarUrl,
            users::Column::IsGuest,
        ])
        .filter(users::Column::Id.is_in(ids.to_vec()))
        .into_model::<UserSummaryRow>()
        .all(conn)
        .await?)
}

/// Reads a full account (including e-mail) for authentication. Requires `drocsid_auth`.
pub async fn find_user_for_auth_by_email(
    conn: &impl ConnectionTrait,
    email: &str,
) -> Result<Option<users::Model>, StoreError> {
    Ok(users::Entity::find()
        .filter(users::Column::Email.eq(email))
        .one(conn)
        .await?)
}

/// Reads a full account (including e-mail) by ID. Requires `drocsid_auth`.
pub async fn find_user_for_auth_by_id(
    conn: &impl ConnectionTrait,
    id: Uuid,
) -> Result<Option<users::Model>, StoreError> {
    Ok(users::Entity::find_by_id(id).one(conn).await?)
}

/// Updates the caller's profile and returns the public projection.
///
/// Requires `drocsid_app` inside a transaction bound to `id`.
pub async fn update_profile(
    conn: &impl ConnectionTrait,
    id: Uuid,
    update: ProfileUpdate<'_>,
) -> Result<Option<PublicUser>, StoreError> {
    let mut query = users::Entity::update_many();
    let mut changed = false;

    if let Some(value) = update.display_name {
        query = query.col_expr(users::Column::DisplayName, Expr::value(value.to_owned()));
        changed = true;
    }
    if let Some(value) = update.bio {
        query = query.col_expr(users::Column::Bio, Expr::value(value.to_owned()));
        changed = true;
    }
    if let Some(value) = update.avatar_url {
        query = query.col_expr(users::Column::AvatarUrl, Expr::value(value.to_owned()));
        changed = true;
    }
    if let Some(value) = update.banner_url {
        query = query.col_expr(users::Column::BannerUrl, Expr::value(value.to_owned()));
        changed = true;
    }

    if changed {
        query.filter(users::Column::Id.eq(id)).exec(conn).await?;
    }

    find_public_user(conn, id).await
}

fn public_query() -> sea_orm::Select<users::Entity> {
    users::Entity::find().select_only().columns([
        users::Column::Id,
        users::Column::Handle,
        users::Column::DisplayName,
        users::Column::Bio,
        users::Column::AvatarUrl,
        users::Column::BannerUrl,
        users::Column::IsGuest,
        users::Column::CreatedAt,
        users::Column::AnonymizedAt,
    ])
}
