//! Applies local development passwords to the RLS roles created by the bootstrap migration.
//!
//! Passwords never live in the repository: they come from `DROCSID_APP_PASSWORD` and
//! `DROCSID_AUTH_PASSWORD` when present, so `make migrate` (which loads `.env`) can prepare a
//! local database. In CI and production the migration is a no-op; there, passwords are managed
//! out of band, as `docs/data-model.md` requires.

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        set_role_password(manager, "drocsid_app", "DROCSID_APP_PASSWORD").await?;
        set_role_password(manager, "drocsid_auth", "DROCSID_AUTH_PASSWORD").await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        // Passwords are local state; there is nothing meaningful to revert.
        Ok(())
    }
}

async fn set_role_password(
    manager: &SchemaManager<'_>,
    role: &str,
    env_key: &str,
) -> Result<(), DbErr> {
    let Ok(password) = std::env::var(env_key) else {
        return Ok(());
    };
    if password.trim().is_empty() {
        return Ok(());
    }

    // Role names are internal constants, so only the password needs quoting.
    // `standard_conforming_strings` is on by default; doubling single quotes is enough.
    let quoted = password.replace('\'', "''");
    let sql = match role {
        "drocsid_app" => format!("ALTER ROLE drocsid_app PASSWORD '{quoted}'"),
        "drocsid_auth" => format!("ALTER ROLE drocsid_auth PASSWORD '{quoted}'"),
        _ => return Ok(()),
    };

    manager.get_connection().execute_unprepared(&sql).await?;
    Ok(())
}
