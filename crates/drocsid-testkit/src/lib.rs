//! Shared test helpers, fixtures, and RLS session helpers for integration tests.

use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, DatabaseTransaction, DbErr, Statement,
    TransactionTrait,
};
use uuid::Uuid;

/// Begins a transaction bound to `user_id` via `drocsid_store::session::bind_session`.
/// Optionally switches role with `SET LOCAL ROLE` in test environments.
pub async fn begin_as(
    db: &DatabaseConnection,
    role: Option<&str>,
    user_id: Uuid,
    request_id: &str,
) -> Result<DatabaseTransaction, DbErr> {
    let txn = db.begin().await?;
    if let Some(role_name) = role {
        txn.execute_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            format!("SET LOCAL ROLE {role_name}"),
        ))
        .await?;
    }
    drocsid_store::session::bind_session(&txn, user_id, request_id).await?;
    Ok(txn)
}
