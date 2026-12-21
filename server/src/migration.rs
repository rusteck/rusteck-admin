//! Schema migrations. The first migration creates every table from its entity.

use sea_orm::{EntityTrait, Schema};
use sea_orm_migration::prelude::*;

use crate::entity::*;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(InitialSchema),
            Box::new(MenuPermission),
            Box::new(Security),
            Box::new(LogBodies),
            Box::new(DictsParams),
            Box::new(Files),
            Box::new(DataScope),
            Box::new(MenuOptions),
            Box::new(Jobs),
            Box::new(ApiTokens),
            Box::new(ErrorLogs),
            Box::new(FileCategories),
            Box::new(ExportTemplates),
            Box::new(ExportTemplateRoles),
            Box::new(TokenScopes),
            Box::new(Forms),
            Box::new(Tenants),
            Box::new(Queue),
            Box::new(QueuePriority),
            Box::new(OrgStructure),
            Box::new(RoleCodePerTenant),
            Box::new(PositionCodePerTenant),
        ]
    }
}

#[derive(DeriveMigrationName)]
struct InitialSchema;

/// Adds `sys_menus.permission` (button codes) to databases created before it existed.
struct MenuPermission;

// Named by hand: `DeriveMigrationName` uses the module name, which every migration here shares.
impl MigrationName for MenuPermission {
    fn name(&self) -> &str {
        "m20261214_000001_menu_permission"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for MenuPermission {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // New databases already have it: the initial migration builds tables from the current entities.
        if manager.has_column("sys_menus", "permission").await? {
            return Ok(());
        }
        manager
            .alter_table(
                Table::alter()
                    .table(Alias::new("sys_menus"))
                    .add_column(ColumnDef::new(Alias::new("permission")).string().null())
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(Table::alter().table(Alias::new("sys_menus")).drop_column(Alias::new("permission")).to_owned())
            .await
    }
}

async fn create<E: EntityTrait>(manager: &SchemaManager<'_>, entity: E) -> Result<(), DbErr> {
    let schema = Schema::new(manager.get_database_backend());
    manager.create_table(schema.create_table_from_entity(entity).if_not_exists().to_owned()).await?;
    for mut index in schema.create_index_from_entity(entity) {
        manager.create_index(index.if_not_exists().to_owned()).await?;
    }
    Ok(())
}

#[async_trait::async_trait]
impl MigrationTrait for InitialSchema {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, user::Entity).await?;
        create(manager, role::Entity).await?;
        create(manager, user_role::Entity).await?;
        create(manager, menu::Entity).await?;
        create(manager, role_menu::Entity).await?;
        create(manager, api::Entity).await?;
        create(manager, role_api::Entity).await?;
        create(manager, operation_log::Entity).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            "sys_operation_logs",
            "sys_role_apis",
            "sys_apis",
            "sys_role_menus",
            "sys_menus",
            "sys_user_roles",
            "sys_roles",
            "sys_users",
        ] {
            manager.drop_table(Table::drop().table(Alias::new(table)).if_exists().to_owned()).await?;
        }
        Ok(())
    }
}

async fn add_column_if_missing(manager: &SchemaManager<'_>, table: &str, column: ColumnDef) -> Result<(), DbErr> {
    let mut column = column;
    let name = column.get_column_name();
    if manager.has_column(table, &name).await? {
        return Ok(());
    }
    manager.alter_table(Table::alter().table(Alias::new(table)).add_column(&mut column).to_owned()).await
}

/// Login log, token blacklist, seed history and `sys_users.token_version`.
struct Security;

impl MigrationName for Security {
    fn name(&self) -> &str {
        "m20261215_000001_security"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Security {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, login_log::Entity).await?;
        create(manager, jwt_blacklist::Entity).await?;
        create(manager, seed_history::Entity).await?;
        add_column_if_missing(
            manager,
            "sys_users",
            ColumnDef::new(Alias::new("token_version")).integer().not_null().default(0).to_owned(),
        )
        .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in ["sys_seed_history", "sys_jwt_blacklist", "sys_login_logs"] {
            manager.drop_table(Table::drop().table(Alias::new(table)).if_exists().to_owned()).await?;
        }
        manager
            .alter_table(
                Table::alter().table(Alias::new("sys_users")).drop_column(Alias::new("token_version")).to_owned(),
            )
            .await
    }
}

/// `sys_operation_logs.request_body` / `response_body`.
struct LogBodies;

impl MigrationName for LogBodies {
    fn name(&self) -> &str {
        "m20261215_000002_log_bodies"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for LogBodies {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for column in ["request_body", "response_body"] {
            add_column_if_missing(
                manager,
                "sys_operation_logs",
                ColumnDef::new(Alias::new(column)).text().null().to_owned(),
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for column in ["request_body", "response_body"] {
            manager
                .alter_table(
                    Table::alter().table(Alias::new("sys_operation_logs")).drop_column(Alias::new(column)).to_owned(),
                )
                .await?;
        }
        Ok(())
    }
}

/// Dictionaries and parameters.
struct DictsParams;

impl MigrationName for DictsParams {
    fn name(&self) -> &str {
        "m20261215_000003_dicts_params"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for DictsParams {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, dict::Entity).await?;
        create(manager, dict_item::Entity).await?;
        create(manager, param::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in ["sys_params", "sys_dict_items", "sys_dicts"] {
            manager.drop_table(Table::drop().table(Alias::new(table)).if_exists().to_owned()).await?;
        }
        Ok(())
    }
}

/// Media library.
struct Files;

impl MigrationName for Files {
    fn name(&self) -> &str {
        "m20261215_000004_files"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Files {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, file::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Alias::new("sys_files")).if_exists().to_owned()).await
    }
}

/// Data scope and home page per role, the active role per user.
struct DataScope;

impl MigrationName for DataScope {
    fn name(&self) -> &str {
        "m20261216_000001_data_scope"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for DataScope {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, role_data_role::Entity).await?;
        add_column_if_missing(
            manager,
            "sys_roles",
            ColumnDef::new(Alias::new("data_scope")).string().not_null().default("all").to_owned(),
        )
        .await?;
        add_column_if_missing(
            manager,
            "sys_roles",
            ColumnDef::new(Alias::new("home_path")).string().not_null().default("/dashboard").to_owned(),
        )
        .await?;
        add_column_if_missing(
            manager,
            "sys_users",
            ColumnDef::new(Alias::new("active_role_id")).big_integer().null().to_owned(),
        )
        .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for (table, column) in
            [("sys_roles", "data_scope"), ("sys_roles", "home_path"), ("sys_users", "active_role_id")]
        {
            manager
                .alter_table(Table::alter().table(Alias::new(table)).drop_column(Alias::new(column)).to_owned())
                .await?;
        }
        manager.drop_table(Table::drop().table(Alias::new("sys_role_data_roles")).if_exists().to_owned()).await
    }
}

/// Page cache, external links and query parameters on menus.
struct MenuOptions;

impl MigrationName for MenuOptions {
    fn name(&self) -> &str {
        "m20261216_000002_menu_options"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for MenuOptions {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let columns = [
            ColumnDef::new(Alias::new("keep_alive")).boolean().not_null().default(false).to_owned(),
            ColumnDef::new(Alias::new("link")).string().null().to_owned(),
            ColumnDef::new(Alias::new("embed")).boolean().not_null().default(false).to_owned(),
            ColumnDef::new(Alias::new("query")).string().null().to_owned(),
        ];
        for column in columns {
            add_column_if_missing(manager, "sys_menus", column).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for column in ["keep_alive", "link", "embed", "query"] {
            manager
                .alter_table(Table::alter().table(Alias::new("sys_menus")).drop_column(Alias::new(column)).to_owned())
                .await?;
        }
        Ok(())
    }
}

/// Scheduled jobs and their runs.
struct Jobs;

impl MigrationName for Jobs {
    fn name(&self) -> &str {
        "m20261216_000003_jobs"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Jobs {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, job::Entity).await?;
        create(manager, job_log::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in ["sys_job_logs", "sys_jobs"] {
            manager.drop_table(Table::drop().table(Alias::new(table)).if_exists().to_owned()).await?;
        }
        Ok(())
    }
}

/// Long-lived API tokens.
struct ApiTokens;

impl MigrationName for ApiTokens {
    fn name(&self) -> &str {
        "m20261220_000001_api_tokens"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for ApiTokens {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, api_token::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Alias::new("sys_api_tokens")).if_exists().to_owned()).await
    }
}

/// Server errors and panics, for the error log page.
struct ErrorLogs;

impl MigrationName for ErrorLogs {
    fn name(&self) -> &str {
        "m20261220_000002_error_logs"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for ErrorLogs {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, error_log::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Alias::new("sys_error_logs")).if_exists().to_owned()).await
    }
}

/// Media library categories, and each file's category.
struct FileCategories;

impl MigrationName for FileCategories {
    fn name(&self) -> &str {
        "m20261220_000003_file_categories"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for FileCategories {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, file_category::Entity).await?;
        // New installs already have the column and its index (from the entity); MySQL has no
        // `CREATE INDEX IF NOT EXISTS`, so only an older table gets them here.
        if manager.has_column("sys_files", "category_id").await? {
            return Ok(());
        }
        add_column_if_missing(
            manager,
            "sys_files",
            ColumnDef::new(Alias::new("category_id")).big_integer().null().to_owned(),
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx-sys_files-category_id")
                    .table(Alias::new("sys_files"))
                    .col(Alias::new("category_id"))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Alias::new("sys_file_categories")).if_exists().to_owned()).await?;
        manager
            .alter_table(
                Table::alter().table(Alias::new("sys_files")).drop_column(Alias::new("category_id")).to_owned(),
            )
            .await
    }
}

/// Configurable spreadsheet export/import layouts.
struct ExportTemplates;

impl MigrationName for ExportTemplates {
    fn name(&self) -> &str {
        "m20261220_000004_export_templates"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for ExportTemplates {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, export_template::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Alias::new("sys_export_templates")).if_exists().to_owned()).await
    }
}

/// Per-template role restriction, for tables created before it.
struct ExportTemplateRoles;

impl MigrationName for ExportTemplateRoles {
    fn name(&self) -> &str {
        "m20261221_000001_export_template_roles"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for ExportTemplateRoles {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        add_column_if_missing(
            manager,
            "sys_export_templates",
            ColumnDef::new(Alias::new("role_ids")).string_len(2000).not_null().default("[]").to_owned(),
        )
        .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter().table(Alias::new("sys_export_templates")).drop_column(Alias::new("role_ids")).to_owned(),
            )
            .await
    }
}

/// API token scopes and rate limits, for tables created before them.
struct TokenScopes;

impl MigrationName for TokenScopes {
    fn name(&self) -> &str {
        "m20261221_000002_token_scopes"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for TokenScopes {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        add_column_if_missing(manager, "sys_api_tokens", ColumnDef::new(Alias::new("scopes")).text().null().to_owned())
            .await?;
        add_column_if_missing(
            manager,
            "sys_api_tokens",
            ColumnDef::new(Alias::new("rate_limit")).integer().null().to_owned(),
        )
        .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for column in ["scopes", "rate_limit"] {
            manager
                .alter_table(
                    Table::alter().table(Alias::new("sys_api_tokens")).drop_column(Alias::new(column)).to_owned(),
                )
                .await?;
        }
        Ok(())
    }
}

/// Form designer: forms and their answers.
struct Forms;

impl MigrationName for Forms {
    fn name(&self) -> &str {
        "m20261221_000003_forms"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Forms {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, form::Entity).await?;
        create(manager, form_submission::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in ["sys_form_submissions", "sys_forms"] {
            manager.drop_table(Table::drop().table(Alias::new(table)).if_exists().to_owned()).await?;
        }
        Ok(())
    }
}

/// Multi-tenancy: tenants, and the tenant owning users, roles and forms.
struct Tenants;

impl MigrationName for Tenants {
    fn name(&self) -> &str {
        "m20261222_000001_tenants"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Tenants {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, tenant::Entity).await?;
        for table in ["sys_users", "sys_roles", "sys_forms"] {
            add_column_if_missing(
                manager,
                table,
                ColumnDef::new(Alias::new("tenant_id")).big_integer().not_null().default(0).to_owned(),
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Alias::new("sys_tenants")).if_exists().to_owned()).await
    }
}

/// Background tasks, notifications and background exports.
struct Queue;

impl MigrationName for Queue {
    fn name(&self) -> &str {
        "m20261223_000001_queue"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Queue {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, queue_job::Entity).await?;
        create(manager, notification::Entity).await?;
        create(manager, export::Entity).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in ["sys_exports", "sys_notifications", "sys_queue_jobs"] {
            manager.drop_table(Table::drop().table(Alias::new(table)).if_exists().to_owned()).await?;
        }
        Ok(())
    }
}

/// Higher-priority jobs run before lower-priority ones that are equally due.
struct QueuePriority;

impl MigrationName for QueuePriority {
    fn name(&self) -> &str {
        "m20261224_000001_queue_priority"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for QueuePriority {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        add_column_if_missing(
            manager,
            "sys_queue_jobs",
            ColumnDef::new(Alias::new("priority")).integer().not_null().default(0).to_owned(),
        )
        .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter().table(Alias::new("sys_queue_jobs")).drop_column(Alias::new("priority")).to_owned(),
            )
            .await
    }
}

/// Departments, positions, and user org fields.
struct OrgStructure;

impl MigrationName for OrgStructure {
    fn name(&self) -> &str {
        "m20261224_000001_org_structure"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for OrgStructure {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create(manager, department::Entity).await?;
        create(manager, position::Entity).await?;
        add_column_if_missing(
            manager,
            "sys_users",
            ColumnDef::new(Alias::new("dept_id")).big_integer().null().to_owned(),
        )
        .await?;
        add_column_if_missing(
            manager,
            "sys_users",
            ColumnDef::new(Alias::new("position_id")).big_integer().null().to_owned(),
        )
        .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in ["sys_positions", "sys_departments"] {
            manager.drop_table(Table::drop().table(Alias::new(table)).if_exists().to_owned()).await?;
        }
        for column in ["dept_id", "position_id"] {
            manager
                .alter_table(Table::alter().table(Alias::new("sys_users")).drop_column(Alias::new(column)).to_owned())
                .await?;
        }
        Ok(())
    }
}

/// Role codes are unique within a tenant, not across all of them: two tenants may each have a
/// `finance` role. Replaces the old single-column unique on `sys_roles.code` with one on
/// `(tenant_id, code)`. Existing codes are already globally unique, so the new index always fits.
struct RoleCodePerTenant;

/// The unique index on `(tenant_id, code)`.
pub const ROLE_CODE_INDEX: &str = "ux-sys_roles-tenant_id-code";

impl MigrationName for RoleCodePerTenant {
    fn name(&self) -> &str {
        "m20261225_000001_role_code_per_tenant"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for RoleCodePerTenant {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        drop_code_unique(manager, "sys_roles").await?;
        if !manager.has_index("sys_roles", ROLE_CODE_INDEX).await? {
            manager
                .create_index(
                    Index::create()
                        .name(ROLE_CODE_INDEX)
                        .table(Alias::new("sys_roles"))
                        .col(Alias::new("tenant_id"))
                        .col(Alias::new("code"))
                        .unique()
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Fails, as it should, once two tenants share a code.
        manager.drop_index(Index::drop().name(ROLE_CODE_INDEX).table(Alias::new("sys_roles")).to_owned()).await?;
        manager
            .create_index(
                Index::create()
                    .name("sys_roles_code_key")
                    .table(Alias::new("sys_roles"))
                    .col(Alias::new("code"))
                    .unique()
                    .to_owned(),
            )
            .await
    }
}

/// Position codes are unique within a tenant, like role codes ([`RoleCodePerTenant`]): replaces the
/// unique on `sys_positions.code` with one on `(tenant_id, code)`, keeping every position and id.
struct PositionCodePerTenant;

/// The unique index on `(tenant_id, code)`.
pub const POSITION_CODE_INDEX: &str = "ux-sys_positions-tenant_id-code";

impl MigrationName for PositionCodePerTenant {
    fn name(&self) -> &str {
        "m20261226_000001_position_code_per_tenant"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for PositionCodePerTenant {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        drop_code_unique(manager, "sys_positions").await?;
        if !manager.has_index("sys_positions", POSITION_CODE_INDEX).await? {
            manager
                .create_index(
                    Index::create()
                        .name(POSITION_CODE_INDEX)
                        .table(Alias::new("sys_positions"))
                        .col(Alias::new("tenant_id"))
                        .col(Alias::new("code"))
                        .unique()
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Fails, as it should, once two tenants share a code.
        manager
            .drop_index(Index::drop().name(POSITION_CODE_INDEX).table(Alias::new("sys_positions")).to_owned())
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("sys_positions_code_key")
                    .table(Alias::new("sys_positions"))
                    .col(Alias::new("code"))
                    .unique()
                    .to_owned(),
            )
            .await
    }
}

/// Drops the unique on `{table}.code` alone, whatever the database named it. `table` is one of
/// ours (`sys_roles`, `sys_positions`), never user input.
async fn drop_code_unique(manager: &SchemaManager<'_>, table: &'static str) -> Result<(), DbErr> {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    let db = manager.get_connection();
    let backend = manager.get_database_backend();
    let names = |sql: String| async move {
        let rows = db.query_all_raw(Statement::from_string(backend, sql)).await?;
        rows.iter().map(|r| r.try_get_by_index::<String>(0)).collect::<Result<Vec<_>, _>>()
    };
    match backend {
        DbBackend::Postgres => {
            // `UNIQUE` on the column, as the entity once declared it: `sys_roles_code_key`.
            let found = names(format!(
                "SELECT c.conname::text FROM pg_constraint c \
                 JOIN pg_class t ON t.oid = c.conrelid \
                 JOIN pg_namespace n ON n.oid = t.relnamespace \
                 JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = c.conkey[1] \
                 WHERE t.relname = '{table}' AND n.nspname = current_schema() \
                 AND c.contype = 'u' AND array_length(c.conkey, 1) = 1 AND a.attname = 'code'",
            ))
            .await?;
            for name in found {
                db.execute_unprepared(&format!("ALTER TABLE {table} DROP CONSTRAINT \"{name}\"")).await?;
            }
        }
        DbBackend::MySql => {
            // MySQL names a column's `UNIQUE` after the column: `code`.
            let found = names(format!(
                "SELECT INDEX_NAME FROM information_schema.STATISTICS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '{table}' AND NON_UNIQUE = 0 \
                 AND INDEX_NAME <> 'PRIMARY' \
                 GROUP BY INDEX_NAME HAVING COUNT(*) = 1 AND MAX(COLUMN_NAME) = 'code'",
            ))
            .await?;
            for name in found {
                db.execute_unprepared(&format!("ALTER TABLE `{table}` DROP INDEX `{name}`")).await?;
            }
        }
        DbBackend::Sqlite => {
            // A `UNIQUE` in the table definition (origin `u`) can't be dropped: rebuild the table.
            let found = names(format!(
                "SELECT il.name FROM pragma_index_list('{table}') il \
                 WHERE il.\"unique\" = 1 AND il.origin IN ('u', 'c') \
                 AND (SELECT COUNT(*) FROM pragma_index_info(il.name)) = 1 \
                 AND (SELECT ii.name FROM pragma_index_info(il.name) ii) = 'code'",
            ))
            .await?;
            let inline = found.iter().any(|n| n.starts_with("sqlite_autoindex_"));
            for name in found.iter().filter(|n| !n.starts_with("sqlite_autoindex_")) {
                db.execute_unprepared(&format!("DROP INDEX \"{name}\"")).await?;
            }
            if inline {
                match table {
                    "sys_roles" => rebuild_sqlite(manager, role::Entity, ROLE_COLUMNS).await?,
                    "sys_positions" => rebuild_sqlite(manager, position::Entity, POSITION_COLUMNS).await?,
                    _ => return Err(DbErr::Migration(format!("no SQLite rebuild for {table}"))),
                }
            }
        }
        _ => {}
    }
    Ok(())
}

const ROLE_COLUMNS: &str = "id, name, code, description, data_scope, home_path, tenant_id, created_at, updated_at";
const POSITION_COLUMNS: &str = "id, tenant_id, name, code, sort, enabled, created_at, updated_at";

/// Recreates an entity's table from the entity (no longer unique on `code`), keeping every row
/// and id.
async fn rebuild_sqlite<E: EntityTrait>(manager: &SchemaManager<'_>, entity: E, columns: &str) -> Result<(), DbErr> {
    use sea_orm::ConnectionTrait;
    let table = entity.table_name();
    let db = manager.get_connection();
    let schema = Schema::new(manager.get_database_backend());
    db.execute_unprepared(&format!("ALTER TABLE {table} RENAME TO {table}_old")).await?;
    manager.create_table(schema.create_table_from_entity(entity).to_owned()).await?;
    db.execute_unprepared(&format!("INSERT INTO {table} ({columns}) SELECT {columns} FROM {table}_old")).await?;
    db.execute_unprepared(&format!("DROP TABLE {table}_old")).await?;
    // The old table's indexes went with it.
    for mut index in schema.create_index_from_entity(entity) {
        manager.create_index(index.if_not_exists().to_owned()).await?;
    }
    Ok(())
}
