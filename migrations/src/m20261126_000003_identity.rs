use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(users_table()).await?;
        manager.create_table(identities_table()).await?;
        manager.create_table(auth_tokens_table()).await?;
        manager.create_table(relationships_table()).await?;

        manager
            .create_index(
                Index::create()
                    .name("users_handle_key")
                    .table(app(Users::Table))
                    .col(Users::Handle)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("users_email_unique")
                    .table(app(Users::Table))
                    .col(Users::Email)
                    .unique()
                    .and_where(Expr::col(Users::Email).is_not_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("identities_user_idx")
                    .table(auth(Identities::Table))
                    .col(Identities::UserId)
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("identities_provider_subject_key")
                    .table(auth(Identities::Table))
                    .col(Identities::Provider)
                    .col(Identities::Subject)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("auth_tokens_user_idx")
                    .table(auth(AuthTokens::Table))
                    .col(AuthTokens::UserId)
                    .col(AuthTokens::Kind)
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("auth_tokens_family_idx")
                    .table(auth(AuthTokens::Table))
                    .col(AuthTokens::FamilyId)
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("auth_tokens_token_hash_key")
                    .table(auth(AuthTokens::Table))
                    .col(AuthTokens::TokenHash)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("relationships_target_idx")
                    .table(app(Relationships::Table))
                    .col(Relationships::TargetId)
                    .col(Relationships::Kind)
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared(include_str!("sql/0003_identity_policies.sql"))
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP TABLE IF EXISTS app.relationships;
                 DROP TABLE IF EXISTS auth.auth_tokens;
                 DROP TABLE IF EXISTS auth.identities;
                 DROP TABLE IF EXISTS app.users;",
            )
            .await?;
        Ok(())
    }
}

fn app<T: IntoIden>(table: T) -> (Alias, T) {
    (Alias::new("app"), table)
}

fn auth<T: IntoIden>(table: T) -> (Alias, T) {
    (Alias::new("auth"), table)
}

fn users_table() -> TableCreateStatement {
    Table::create()
        .table(app(Users::Table))
        .col(ColumnDef::new(Users::Id).uuid().not_null().primary_key())
        .col(
            ColumnDef::new(Users::Handle)
                .custom(Alias::new("citext"))
                .not_null(),
        )
        .col(ColumnDef::new(Users::DisplayName).text().not_null())
        .col(ColumnDef::new(Users::Email).custom(Alias::new("citext")))
        .col(ColumnDef::new(Users::Bio).text())
        .col(ColumnDef::new(Users::AvatarUrl).text())
        .col(ColumnDef::new(Users::BannerUrl).text())
        .col(
            ColumnDef::new(Users::IsGuest)
                .boolean()
                .not_null()
                .default(false),
        )
        .col(
            ColumnDef::new(Users::CreatedAt)
                .timestamp_with_time_zone()
                .not_null()
                .default(Expr::current_timestamp()),
        )
        .col(ColumnDef::new(Users::AnonymizedAt).timestamp_with_time_zone())
        .check(Check::named(
            "users_display_name_check",
            Expr::cust("length(display_name) BETWEEN 1 AND 64"),
        ))
        .check(Check::named(
            "users_bio_check",
            Expr::cust("length(bio) <= 500"),
        ))
        .to_owned()
}

fn identities_table() -> TableCreateStatement {
    Table::create()
        .table(auth(Identities::Table))
        .col(
            ColumnDef::new(Identities::Id)
                .uuid()
                .not_null()
                .primary_key(),
        )
        .col(ColumnDef::new(Identities::UserId).uuid().not_null())
        .col(ColumnDef::new(Identities::Provider).text().not_null())
        .col(ColumnDef::new(Identities::Subject).text().not_null())
        .col(ColumnDef::new(Identities::SecretHash).text())
        .col(ColumnDef::new(Identities::EmailVerifiedAt).timestamp_with_time_zone())
        .col(
            ColumnDef::new(Identities::CreatedAt)
                .timestamp_with_time_zone()
                .not_null()
                .default(Expr::current_timestamp()),
        )
        .foreign_key(
            ForeignKey::create()
                .name("identities_user_id_fkey")
                .from(auth(Identities::Table), Identities::UserId)
                .to(app(Users::Table), Users::Id)
                .on_delete(ForeignKeyAction::Cascade),
        )
        .check(Check::named(
            "identities_provider_check",
            Expr::cust("provider IN ('password','google','steam','discord')"),
        ))
        .check(Check::named(
            "identities_password_secret_check",
            Expr::cust("provider <> 'password' OR secret_hash IS NOT NULL"),
        ))
        .to_owned()
}

fn auth_tokens_table() -> TableCreateStatement {
    Table::create()
        .table(auth(AuthTokens::Table))
        .col(
            ColumnDef::new(AuthTokens::Id)
                .uuid()
                .not_null()
                .primary_key(),
        )
        .col(ColumnDef::new(AuthTokens::UserId).uuid().not_null())
        .col(ColumnDef::new(AuthTokens::Kind).text().not_null())
        .col(ColumnDef::new(AuthTokens::TokenHash).binary().not_null())
        .col(ColumnDef::new(AuthTokens::FamilyId).uuid().not_null())
        .col(
            ColumnDef::new(AuthTokens::ExpiresAt)
                .timestamp_with_time_zone()
                .not_null(),
        )
        .col(ColumnDef::new(AuthTokens::UsedAt).timestamp_with_time_zone())
        .col(
            ColumnDef::new(AuthTokens::CreatedAt)
                .timestamp_with_time_zone()
                .not_null()
                .default(Expr::current_timestamp()),
        )
        .foreign_key(
            ForeignKey::create()
                .name("auth_tokens_user_id_fkey")
                .from(auth(AuthTokens::Table), AuthTokens::UserId)
                .to(app(Users::Table), Users::Id)
                .on_delete(ForeignKeyAction::Cascade),
        )
        .check(Check::named(
            "auth_tokens_kind_check",
            Expr::cust("kind IN ('email_verify','password_reset','refresh')"),
        ))
        .to_owned()
}

fn relationships_table() -> TableCreateStatement {
    Table::create()
        .table(app(Relationships::Table))
        .col(ColumnDef::new(Relationships::UserId).uuid().not_null())
        .col(ColumnDef::new(Relationships::TargetId).uuid().not_null())
        .col(ColumnDef::new(Relationships::Kind).text().not_null())
        .col(
            ColumnDef::new(Relationships::CreatedAt)
                .timestamp_with_time_zone()
                .not_null()
                .default(Expr::current_timestamp()),
        )
        .primary_key(
            Index::create()
                .col(Relationships::UserId)
                .col(Relationships::TargetId),
        )
        .foreign_key(
            ForeignKey::create()
                .name("relationships_user_id_fkey")
                .from(app(Relationships::Table), Relationships::UserId)
                .to(app(Users::Table), Users::Id)
                .on_delete(ForeignKeyAction::Cascade),
        )
        .foreign_key(
            ForeignKey::create()
                .name("relationships_target_id_fkey")
                .from(app(Relationships::Table), Relationships::TargetId)
                .to(app(Users::Table), Users::Id)
                .on_delete(ForeignKeyAction::Cascade),
        )
        .check(Check::named(
            "relationships_kind_check",
            Expr::cust("kind IN ('friend','request_out','request_in','blocked')"),
        ))
        .check(Check::named(
            "relationships_no_self_check",
            Expr::cust("user_id <> target_id"),
        ))
        .to_owned()
}

#[derive(DeriveIden)]
enum Users {
    #[sea_orm(iden = "users")]
    Table,
    Id,
    Handle,
    DisplayName,
    Email,
    Bio,
    AvatarUrl,
    BannerUrl,
    IsGuest,
    CreatedAt,
    AnonymizedAt,
}

#[derive(DeriveIden)]
enum Identities {
    #[sea_orm(iden = "identities")]
    Table,
    Id,
    UserId,
    Provider,
    Subject,
    SecretHash,
    EmailVerifiedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum AuthTokens {
    #[sea_orm(iden = "auth_tokens")]
    Table,
    Id,
    UserId,
    Kind,
    TokenHash,
    FamilyId,
    ExpiresAt,
    UsedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Relationships {
    #[sea_orm(iden = "relationships")]
    Table,
    UserId,
    TargetId,
    Kind,
    CreatedAt,
}
