use std::net::SocketAddr;

use rusteck_server::{auth::Jwt, build_app_with, config::Config};
use sea_orm::{ConnectOptions, Database};
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "rusteck_server=info,tower_http=info".into()),
        )
        .init();

    let config = Config::from_env();
    let mut opts = ConnectOptions::new(&config.database_url);
    opts.sqlx_logging(false);
    let db = Database::connect(opts).await?;

    let mut app =
        build_app_with(db, Jwt::new(&config.jwt_secret, config.jwt_expire_hours), config.settings.clone()).await?;
    if let Some(dir) = &config.static_dir {
        let index = format!("{dir}/index.html");
        app = app.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)));
    }
    let app = app.layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&config.server_addr).await?;
    tracing::info!("listening on http://{}  (docs: /swagger-ui)", config.server_addr);
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
