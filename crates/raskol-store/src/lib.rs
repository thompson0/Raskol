//! PostgreSQL persistence layer via SeaORM and per-transaction RLS session binding.

pub mod entities;
pub mod repositories;
pub mod session;

use std::time::Duration;

use sea_orm::{ConnectOptions, ConnectionTrait, Database, DbBackend, Statement, TransactionTrait};
pub use sea_orm::{DatabaseConnection, DbErr};
use thiserror::Error;

/// Errors raised by database connection or query operations.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Db(#[from] DbErr),

    #[error("invalid stored value: {0}")]
    InvalidValue(String),
}

/// Opens a SeaORM PostgreSQL connection pool with conservative timeouts.
pub async fn connect_pool(
    database_url: &str,
    max_connections: u32,
) -> Result<DatabaseConnection, StoreError> {
    let mut opts = ConnectOptions::new(database_url);
    opts.max_connections(max_connections)
        .min_connections(1)
        .connect_timeout(Duration::from_secs(5))
        .acquire_timeout(Duration::from_secs(5))
        .idle_timeout(Duration::from_secs(300))
        .sqlx_logging(false);

    let db = Database::connect(opts).await?;
    Ok(db)
}

/// Runs a lightweight `SELECT 1` liveness probe against PostgreSQL.
pub async fn health_check(db: &DatabaseConnection) -> Result<(), StoreError> {
    db.execute_raw(Statement::from_string(
        DbBackend::Postgres,
        "SELECT 1".to_owned(),
    ))
    .await?;
    Ok(())
}

/// Starts a transaction bound to `user_id` and `request_id` for RLS-scoped queries.
pub async fn transaction_for_user(
    db: &DatabaseConnection,
    user_id: uuid::Uuid,
    request_id: &str,
) -> Result<sea_orm::DatabaseTransaction, StoreError> {
    let tx = db.begin().await?;
    session::bind_session(&tx, user_id, request_id).await?;
    Ok(tx)
}
