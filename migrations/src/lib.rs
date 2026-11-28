//! SeaORM Migrator for Raskol PostgreSQL schemas, tables, functions, and RLS policies.

pub use sea_orm_migration::prelude::*;

mod m20261126_000001_bootstrap;
mod m20261126_000002_local_role_passwords;
mod m20261126_000003_identity;
mod m20261128_000001_relationship_helpers;
mod m20261128_000002_mfa;

/// Workspace database migrator.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261126_000001_bootstrap::Migration),
            Box::new(m20261126_000002_local_role_passwords::Migration),
            Box::new(m20261126_000003_identity::Migration),
            Box::new(m20261128_000001_relationship_helpers::Migration),
            Box::new(m20261128_000002_mfa::Migration),
        ]
    }
}
