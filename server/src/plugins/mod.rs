//! Compile-time plugins. A plugin brings its own tables, API routes, menus and job handlers, and
//! is switched on by listing it in [`installed`]. Its front-end pages live under
//! `web/src/pages/plugins/<name>/` and its UI slots under `web/src/plugins/<name>/`.
//!
//! See `notice` for a complete example.

pub mod notice;
// codegen:mods (generated plugins are added above this line)

use std::sync::Arc;

use sea_orm::{DatabaseConnection, DatabaseTransaction, EntityTrait, Schema};
use utoipa_axum::router::OpenApiRouter;

use crate::{jobs::Handler, queue::Task, seed::Page, state::AppState};

#[sea_orm_migration::async_trait::async_trait]
pub trait Plugin: Send + Sync + 'static {
    /// Unique, lower-case; also the URL segment (`/api/plugins/<name>/…`).
    fn name(&self) -> &'static str;
    fn version(&self) -> &'static str;
    fn description(&self) -> &'static str;

    /// The database its tables live in: an alias from `DATABASE_URL_<ALIAS>`, or `None` for the
    /// main one. Its routes read it with [`AppState::db_for`](crate::state::AppState::db_for).
    fn database(&self) -> Option<&'static str> {
        None
    }

    /// Creates or upgrades the plugin's tables. Runs at every start, so it must be idempotent
    /// ([`create_table`] is).
    async fn migrate(&self, _db: &DatabaseConnection) -> anyhow::Result<()> {
        Ok(())
    }

    /// Menus and buttons, added once (recorded as seed step `plugin:<name>`), so an admin's
    /// later edits stick.
    fn pages(&self) -> &'static [Page] {
        &[]
    }

    /// Data to add once, alongside the pages.
    async fn seed(&self, _txn: &DatabaseTransaction) -> anyhow::Result<()> {
        Ok(())
    }

    /// Routes behind the per-role API permission check, mounted under `/api`.
    fn routes(&self) -> OpenApiRouter<AppState> {
        OpenApiRouter::new()
    }

    /// Routes for any signed-in user, mounted under `/api`.
    fn session_routes(&self) -> OpenApiRouter<AppState> {
        OpenApiRouter::new()
    }

    /// Handlers scheduled jobs can run.
    fn jobs(&self) -> Vec<Handler> {
        Vec::new()
    }

    /// Background tasks its code pushes with [`Push`](crate::queue::Push). Start keys with the
    /// plugin's name.
    fn tasks(&self) -> Vec<Task> {
        Vec::new()
    }
}

/// The plugins this build runs. Add yours here.
pub fn installed() -> Vec<Arc<dyn Plugin>> {
    vec![
        Arc::new(notice::NoticePlugin),
        // codegen:installed (generated plugins are added above this line)
    ]
}

/// Adds `tenant_id` to a generated table made before it had one.
pub async fn add_tenant_column(db: &DatabaseConnection, table: &str) -> Result<(), sea_orm::DbErr> {
    use sea_orm::sea_query::{Alias, ColumnDef, Table};
    use sea_orm_migration::SchemaManager;
    let manager = SchemaManager::new(db);
    if manager.has_column(table, "tenant_id").await? {
        return Ok(());
    }
    let column = ColumnDef::new(Alias::new("tenant_id")).big_integer().not_null().default(0).to_owned();
    manager.alter_table(Table::alter().table(Alias::new(table)).add_column(column).to_owned()).await
}

/// Creates an entity's table and indexes unless they exist.
pub async fn create_table<E: EntityTrait>(db: &DatabaseConnection, entity: E) -> Result<(), sea_orm::DbErr> {
    use sea_orm::ConnectionTrait;
    let backend = db.get_database_backend();
    let schema = Schema::new(backend);
    db.execute(&schema.create_table_from_entity(entity).if_not_exists().to_owned()).await?;
    for mut index in schema.create_index_from_entity(entity) {
        db.execute(index.if_not_exists()).await?;
    }
    Ok(())
}
