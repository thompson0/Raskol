use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(mfa_factors_table()).await?;
        manager
            .create_index(
                Index::create()
                    .name("mfa_factors_user_kind_key")
                    .table(auth(MfaFactors::Table))
                    .col(MfaFactors::UserId)
                    .col(MfaFactors::Kind)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager.create_table(recovery_codes_table()).await?;

        manager
            .get_connection()
            .execute_unprepared(include_str!("sql/0005_mfa_policies.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP TABLE IF EXISTS auth.recovery_codes;
                 DROP TABLE IF EXISTS auth.mfa_factors;",
            )
            .await?;
        Ok(())
    }
}

fn auth<T: IntoIden>(table: T) -> (Alias, T) {
    (Alias::new("auth"), table)
}

fn mfa_factors_table() -> TableCreateStatement {
    Table::create()
        .table(auth(MfaFactors::Table))
        .col(
            ColumnDef::new(MfaFactors::Id)
                .uuid()
                .not_null()
                .primary_key(),
        )
        .col(ColumnDef::new(MfaFactors::UserId).uuid().not_null())
        .col(ColumnDef::new(MfaFactors::Kind).text().not_null())
        .col(
            ColumnDef::new(MfaFactors::SecretCiphertext)
                .binary()
                .not_null(),
        )
        .col(ColumnDef::new(MfaFactors::SecretNonce).binary().not_null())
        .col(ColumnDef::new(MfaFactors::KeyId).text().not_null())
        .col(ColumnDef::new(MfaFactors::ConfirmedAt).timestamp_with_time_zone())
        .col(ColumnDef::new(MfaFactors::LastUsedAt).timestamp_with_time_zone())
        .col(
            ColumnDef::new(MfaFactors::CreatedAt)
                .timestamp_with_time_zone()
                .not_null()
                .default(Expr::current_timestamp()),
        )
        .foreign_key(
            ForeignKey::create()
                .name("mfa_factors_user_id_fkey")
                .from(auth(MfaFactors::Table), MfaFactors::UserId)
                .to((Alias::new("app"), Users::Table), Users::Id)
                .on_delete(ForeignKeyAction::Cascade),
        )
        .check(Check::named(
            "mfa_factors_kind_check",
            Expr::cust("kind IN ('totp')"),
        ))
        .to_owned()
}

fn recovery_codes_table() -> TableCreateStatement {
    Table::create()
        .table(auth(RecoveryCodes::Table))
        .col(ColumnDef::new(RecoveryCodes::UserId).uuid().not_null())
        .col(ColumnDef::new(RecoveryCodes::CodeHash).binary().not_null())
        .col(ColumnDef::new(RecoveryCodes::UsedAt).timestamp_with_time_zone())
        .col(
            ColumnDef::new(RecoveryCodes::CreatedAt)
                .timestamp_with_time_zone()
                .not_null()
                .default(Expr::current_timestamp()),
        )
        .primary_key(
            Index::create()
                .col(RecoveryCodes::UserId)
                .col(RecoveryCodes::CodeHash),
        )
        .foreign_key(
            ForeignKey::create()
                .name("recovery_codes_user_id_fkey")
                .from(auth(RecoveryCodes::Table), RecoveryCodes::UserId)
                .to((Alias::new("app"), Users::Table), Users::Id)
                .on_delete(ForeignKeyAction::Cascade),
        )
        .to_owned()
}

#[derive(DeriveIden)]
enum MfaFactors {
    #[sea_orm(iden = "mfa_factors")]
    Table,
    Id,
    UserId,
    Kind,
    SecretCiphertext,
    SecretNonce,
    KeyId,
    ConfirmedAt,
    LastUsedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum RecoveryCodes {
    #[sea_orm(iden = "recovery_codes")]
    Table,
    UserId,
    CodeHash,
    UsedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Users {
    #[sea_orm(iden = "users")]
    Table,
    Id,
}
