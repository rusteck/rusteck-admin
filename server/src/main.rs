use std::net::SocketAddr;

use axum::Router;
use rusteck_server::{auth::Jwt, build_app_with, config::Config, dbsetup};
use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing_subscriber::EnvFilter;

async fn connect(url: &str) -> anyhow::Result<DatabaseConnection> {
    let mut opts = ConnectOptions::new(url);
    opts.sqlx_logging(false);
    Ok(Database::connect(opts).await?)
}

/// Serves the built front end, if there is one, behind `app`.
fn with_static(app: Router, config: &Config) -> Router {
    match &config.static_dir {
        Some(dir) => {
            let index = format!("{dir}/index.html");
            app.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)))
        }
        None => app,
    }
}

/// No database configured: serve the page that picks one until it is saved, then return its URL.
async fn choose_database(config: &Config) -> anyhow::Result<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let token = config.settings.setup_token.as_deref().map(std::sync::Arc::from);
    if let Some(token) = &token {
        tracing::warn!("no database configured: open {} to choose one", rusteck_server::api::setup::setup_link(token));
    }
    let app =
        with_static(dbsetup::router(token, config.database_file.clone(), tx), config).layer(TraceLayer::new_for_http());
    let listener = tokio::net::TcpListener::bind(&config.server_addr).await?;
    tracing::info!("listening on http://{} (database setup)", config.server_addr);
    let (url_tx, url_rx) = tokio::sync::oneshot::channel();
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            if let Ok(url) = rx.await {
                let _ = url_tx.send(url);
            }
        })
        .await?;
    Ok(url_rx.await?)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "rusteck_server=info,tower_http=info".into()),
        )
        .init();

    let mut config = Config::from_env();
    let url = match config.database_url.clone() {
        Some(url) => url,
        None => choose_database(&config).await?,
    };
    let db = connect(&url).await?;
    for (alias, url) in &config.extra_databases {
        let conn = connect(url).await.map_err(|e| anyhow::anyhow!("DATABASE_URL_{}: {e}", alias.to_uppercase()))?;
        tracing::info!(alias, "connected to an extra database");
        config.settings.databases.insert(alias.clone(), conn);
    }

    let app =
        build_app_with(db, Jwt::new(&config.jwt_secret, config.jwt_expire_hours), config.settings.clone()).await?;
    let app = with_static(app, &config).layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&config.server_addr).await?;
    tracing::info!("listening on http://{}  (docs: /swagger-ui)", config.server_addr);
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
