//! rusteck server: an admin back end with RBAC, dynamic menus and per-route API permissions.

pub mod api;
pub mod auth;
pub mod client;
pub mod codegen;
pub mod config;
pub mod datascope;
pub mod entity;
pub mod error;
pub mod excel;
pub mod jobs;
pub mod middleware;
pub mod migration;
pub mod plugins;
pub mod security;
pub mod seed;
pub mod state;
pub mod storage;

use std::sync::{Arc, OnceLock};

use axum::{
    Router,
    http::{HeaderValue, header},
    routing::any,
};
use sea_orm::DatabaseConnection;
use sea_orm_migration::MigratorTrait;
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};
use utoipa_swagger_ui::SwaggerUi;

use crate::{
    auth::Jwt,
    security::{Caches, Security},
    state::AppState,
    storage::Storage,
};

/// Runtime options beyond the database and token signer.
#[derive(Clone, Debug)]
pub struct Settings {
    pub security: Security,
    pub storage: Storage,
    /// Run due jobs from `sys_jobs` in the background. Off in tests.
    pub scheduler: bool,
    pub plugins: Vec<Arc<dyn plugins::Plugin>>,
    /// Repository root the code generator writes into; `None` keeps it read-only (preview only).
    pub codegen_root: Option<std::path::PathBuf>,
}

impl std::fmt::Debug for dyn plugins::Plugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            security: Security::default(),
            storage: Storage::default(),
            scheduler: false,
            plugins: plugins::installed(),
            codegen_root: None,
        }
    }
}

/// Migrates and seeds `db`, registers routes in `sys_apis`, and returns the app
/// (API + Swagger UI) without static files or tracing layers.
pub async fn build_app(db: DatabaseConnection, jwt: Jwt) -> anyhow::Result<Router> {
    build_app_with(db, jwt, Settings::default()).await
}

/// [`build_app`] with explicit settings.
pub async fn build_app_with(db: DatabaseConnection, jwt: Jwt, settings: Settings) -> anyhow::Result<Router> {
    let Settings { security, storage, scheduler, plugins, codegen_root } = settings;
    migration::Migrator::up(&db, None).await?;
    seed::run(&db).await?;
    for plugin in &plugins {
        plugin.migrate(&db).await?;
        seed::plugin(&db, plugin.as_ref()).await?;
    }
    let mut registry = jobs::Registry::with_builtins();
    for plugin in &plugins {
        for handler in plugin.jobs() {
            registry.add(handler);
        }
    }

    let cache = Arc::new(Caches::new(&security));
    let state = AppState {
        db,
        jwt: Arc::new(jwt),
        protected_routes: Arc::new(OnceLock::new()),
        security: Arc::new(security),
        cache,
        storage: Arc::new(storage),
        jobs: Arc::new(registry),
        plugins: Arc::new(plugins),
        codegen_root: codegen_root.map(Arc::new),
    };
    if scheduler {
        jobs::spawn(state.clone());
    }
    let upload_dir = state.storage.dir.clone();
    let (api_router, openapi) = api::router(&state);
    let routes = state.protected_routes.get().map(Vec::as_slice).unwrap_or_default();
    let added = api::apis::sync_routes(&state.db, routes).await?;
    if added > 0 {
        tracing::info!(added, "registered new API routes");
    }
    Ok(Router::new()
        .merge(api_router)
        // Unknown API paths get a JSON 404 rather than the SPA's index.html.
        .route("/api/{*rest}", any(|| async { error::AppError::not_found("api") }))
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", openapi))
        // Uploads: only allow-listed, inert types are stored; nosniff keeps browsers from guessing.
        .nest_service(
            storage::PUBLIC_PREFIX,
            tower::ServiceBuilder::new()
                .layer(SetResponseHeaderLayer::overriding(
                    header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                ))
                .layer(SetResponseHeaderLayer::overriding(
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static("default-src 'none'; img-src 'self'; media-src 'self'; sandbox"),
                ))
                .service(ServeDir::new(&upload_dir)),
        )
        .with_state(state))
}
