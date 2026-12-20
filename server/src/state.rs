use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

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
    /// Fast gate for "wizard still open"; cleared after setup (re-checked against the DB while true).
    pub setup_pending: Arc<AtomicBool>,
    pub mailer: Option<Arc<crate::mail::Mailer>>,
    pub demo: bool,
    /// Published demo accounts (empty unless `demo`).
    pub demo_accounts: Arc<Vec<DemoAccount>>,
    pub ai: Option<Arc<crate::ai::Ai>>,
    /// The whole app, set once built: the MCP endpoint dispatches tool calls through it.
    pub app: Arc<OnceLock<axum::Router>>,
}

/// An account a public demo shows on its login page (`DEMO_ACCOUNTS=user:password,…`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct DemoAccount {
    pub username: String,
    pub password: String,
}

impl DemoAccount {
    /// `admin:secret,demo:123456` → accounts; entries without `:` or a name are skipped.
    pub fn parse_list(raw: &str) -> Vec<Self> {
        raw.split(',')
            .filter_map(|entry| {
                let (user, password) = entry.trim().split_once(':')?;
                let user = user.trim();
                (!user.is_empty()).then(|| Self { username: user.to_owned(), password: password.to_owned() })
            })
            .collect()
    }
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

    /// `true` while the first-run wizard is still required.
    ///
    /// While the in-memory flag is set we re-read the DB (another instance may have finished setup).
    /// Once cleared, we do not touch `sys_params` on every request.
    pub async fn setup_required(&self) -> Result<bool, sea_orm::DbErr> {
        if !self.setup_pending.load(Ordering::Acquire) {
            return Ok(false);
        }
        if crate::api::setup::pending(&self.db).await? {
            return Ok(true);
        }
        self.setup_pending.store(false, Ordering::Release);
        Ok(false)
    }

    pub fn mark_setup_complete(&self) {
        self.setup_pending.store(false, Ordering::Release);
    }
}
