use std::sync::{Arc, OnceLock};

use sea_orm::DatabaseConnection;

use crate::{
    auth::Jwt,
    security::{Caches, Security},
    storage::Storage,
};

/// A route that sits behind the API-permission check, as found in the OpenAPI document.
#[derive(Clone, Debug)]
pub struct RouteInfo {
    pub path: String,
    pub method: String,
    pub group: String,
    pub description: String,
}

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    /// More databases by alias (`DATABASE_URL_<ALIAS>`).
    pub databases: Arc<std::collections::BTreeMap<String, DatabaseConnection>>,
    pub jwt: Arc<Jwt>,
    /// Filled once the router is built; read by `POST /api/apis/sync`.
    pub protected_routes: Arc<OnceLock<Vec<RouteInfo>>>,
    pub security: Arc<std::sync::RwLock<Security>>,
    pub cache: Arc<Caches>,
    /// Captchas, login failures, reset codes: in memory, or in Redis to share between instances.
    pub kv: Arc<crate::kv::Kv>,
    pub storage: Arc<Storage>,
    /// Handlers scheduled jobs can run.
    pub jobs: Arc<crate::jobs::Registry>,
    /// Background tasks and the code behind them.
    pub queue: Arc<crate::queue::Queue>,
    /// Tells open notification streams to look.
    pub hub: Arc<crate::notify::Hub>,
    pub plugins: Arc<Vec<Arc<dyn crate::plugins::Plugin>>>,
    pub codegen_root: Option<Arc<std::path::PathBuf>>,
    pub setup_token: Option<Arc<str>>,
    pub mailer: Option<Arc<crate::mail::Mailer>>,
    pub demo: bool,
    pub ai: Option<Arc<crate::ai::Ai>>,
    /// The whole app, set once built: the MCP endpoint dispatches tool calls through it.
    pub app: Arc<OnceLock<axum::Router>>,
}

impl AppState {
    /// The database named `alias` (checked at start-up for every plugin that uses one).
    pub fn db_for(&self, alias: &str) -> &DatabaseConnection {
        self.databases.get(alias).unwrap_or_else(|| panic!("database {alias} is not configured"))
    }

    /// The login security settings in force now (the system settings page changes them).
    pub fn security(&self) -> Security {
        self.security.read().expect("security lock").clone()
    }
}
