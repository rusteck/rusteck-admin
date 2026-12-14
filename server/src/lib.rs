//! rusteck server: an admin back end with RBAC, dynamic menus and per-route API permissions.

pub mod api;
pub mod auth;
pub mod config;
pub mod entity;
pub mod error;
pub mod middleware;
pub mod migration;
pub mod seed;
pub mod state;

use std::sync::{Arc, OnceLock};

use axum::{Router, routing::any};
use sea_orm::DatabaseConnection;
use sea_orm_migration::MigratorTrait;
use utoipa_swagger_ui::SwaggerUi;

use crate::{auth::Jwt, state::AppState};

/// Migrates and seeds `db`, registers routes in `sys_apis`, and returns the app
/// (API + Swagger UI) without static files or tracing layers.
pub async fn build_app(db: DatabaseConnection, jwt: Jwt) -> anyhow::Result<Router> {
    migration::Migrator::up(&db, None).await?;
    seed::run(&db).await?;

    let state = AppState { db, jwt: Arc::new(jwt), protected_routes: Arc::new(OnceLock::new()) };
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
        .with_state(state))
}
