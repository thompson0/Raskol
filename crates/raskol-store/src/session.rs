use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseTransaction, DbErr, Statement};
use uuid::Uuid;

/// Binds the current PostgreSQL transaction to the authenticated user and request ID
/// using transaction-local GUCs (`SET LOCAL` semantics via `set_config(..., true)`).
///
/// This is the only raw SQL allowed outside migrations, per ADR-023 and `docs/data-model.md`.
pub async fn bind_session(
    tx: &DatabaseTransaction,
    user_id: Uuid,
    request_id: &str,
) -> Result<(), DbErr> {
    tx.execute_raw(Statement::from_sql_and_values(
        DatabaseBackend::Postgres,
        "SELECT set_config('app.user_id', $1, true), set_config('app.request_id', $2, true)",
        vec![user_id.to_string().into(), request_id.into()],
    ))
    .await?;
    Ok(())
}

/// Resets session connection state after release as defense-in-depth against GUC leakage.
pub async fn discard_connection_state(conn: &impl ConnectionTrait) -> Result<(), DbErr> {
    conn.execute_raw(Statement::from_string(
        DatabaseBackend::Postgres,
        "DISCARD ALL".to_owned(),
    ))
    .await?;
    Ok(())
}
