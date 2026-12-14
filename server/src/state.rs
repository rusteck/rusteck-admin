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
    pub jwt: Arc<Jwt>,
    /// Filled once the router is built; read by `POST /api/apis/sync`.
    pub protected_routes: Arc<OnceLock<Vec<RouteInfo>>>,
    pub security: Arc<Security>,
    pub cache: Arc<Caches>,
    pub storage: Arc<Storage>,
    /// Handlers scheduled jobs can run.
    pub jobs: Arc<crate::jobs::Registry>,
    pub plugins: Arc<Vec<Arc<dyn crate::plugins::Plugin>>>,
    pub codegen_root: Option<Arc<std::path::PathBuf>>,
}
