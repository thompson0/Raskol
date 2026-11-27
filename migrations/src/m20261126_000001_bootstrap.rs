use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(include_str!("sql/0001_bootstrap.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP FUNCTION IF EXISTS app.current_request_id();
                 DROP FUNCTION IF EXISTS app.current_user_id();
                 DROP SCHEMA IF EXISTS audit CASCADE;
                 DROP SCHEMA IF EXISTS media CASCADE;
                 DROP SCHEMA IF EXISTS auth CASCADE;
                 DROP SCHEMA IF EXISTS app CASCADE;",
            )
            .await?;
        Ok(())
    }
}
