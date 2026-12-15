//! Choosing the database in the browser. When neither `DATABASE_URL` nor the saved file
//! ([`crate::config::DATABASE_FILE`]) names one, the server starts in this mode: it serves the
//! web app and only these endpoints, so the first-run wizard can test a connection, create the
//! database if asked, and save the URL. The server then starts normally on it, in the same process.

use std::{path::PathBuf, sync::Arc, time::Duration};

use axum::{Json, Router, extract::State, routing::get};
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseBackend};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, oneshot};

use crate::error::{ApiResult, AppError, ok};

#[derive(Clone)]
struct DbSetup {
    token: Option<Arc<str>>,
    file: PathBuf,
    done: Arc<Mutex<Option<oneshot::Sender<String>>>>,
}

#[derive(Serialize)]
struct Status {
    required: bool,
    database: String,
    version: String,
    token_required: bool,
    /// No database is configured yet: pick one first.
    database_required: bool,
}

#[derive(Deserialize)]
struct DbReq {
    url: String,
    /// Create the database (PostgreSQL, MySQL) when it doesn't exist.
    #[serde(default)]
    create: bool,
    #[serde(default)]
    token: String,
}

#[derive(Serialize)]
struct Tested {
    /// `sqlite`, `postgres` or `mysql`.
    backend: String,
    /// The database server's version.
    version: String,
}

/// The routes of database setup mode; `done` receives the URL once it is saved.
pub fn router(token: Option<Arc<str>>, file: PathBuf, done: oneshot::Sender<String>) -> Router {
    let state = DbSetup { token, file, done: Arc::new(Mutex::new(Some(done))) };
    Router::new()
        .route("/api/setup", get(status))
        .route("/api/setup/database/test", axum::routing::post(test))
        .route("/api/setup/database", axum::routing::post(save))
        .with_state(state)
}

async fn status(State(s): State<DbSetup>) -> ApiResult<Status> {
    ok(Status {
        required: true,
        database: String::new(),
        version: env!("CARGO_PKG_VERSION").into(),
        token_required: s.token.is_some(),
        database_required: true,
    })
}

fn backend_name(b: DatabaseBackend) -> &'static str {
    match b {
        DatabaseBackend::Sqlite => "sqlite",
        DatabaseBackend::Postgres => "postgres",
        _ => "mysql",
    }
}

fn check_url(raw: &str) -> Result<url::Url, AppError> {
    let url = url::Url::parse(raw.trim()).map_err(|e| AppError::bad_request(format!("not a database URL: {e}")))?;
    if !matches!(url.scheme(), "postgres" | "postgresql" | "mysql" | "sqlite") {
        return Err(AppError::bad_request("the URL must start with postgres://, mysql:// or sqlite://"));
    }
    Ok(url)
}

/// The database a server URL names, when it is a plain identifier.
fn db_name(url: &url::Url) -> Result<String, AppError> {
    let name = url.path().trim_start_matches('/').to_owned();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || name.len() > 63 {
        return Err(AppError::bad_request("the database name must be letters, digits and _"));
    }
    Ok(name)
}

async fn connect(url: &str) -> Result<sea_orm::DatabaseConnection, AppError> {
    let mut opts = ConnectOptions::new(url);
    opts.sqlx_logging(false).connect_timeout(Duration::from_secs(5)).max_connections(1);
    Database::connect(opts).await.map_err(|e| AppError::bad_request(format!("cannot connect: {e}")))
}

/// Creates the database the URL names, connecting to the server without it.
async fn create_database(url: &url::Url) -> Result<(), AppError> {
    let name = db_name(url)?;
    let mut server = url.clone();
    let sql = match url.scheme() {
        "mysql" => {
            server.set_path("/");
            format!("CREATE DATABASE IF NOT EXISTS `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci")
        }
        _ => {
            server.set_path("/postgres");
            format!("CREATE DATABASE \"{name}\"")
        }
    };
    let conn = connect(server.as_str()).await?;
    if url.scheme() != "mysql" {
        let exists = conn
            .query_one_raw(sea_orm::Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                "SELECT 1 FROM pg_database WHERE datname = $1",
                [name.clone().into()],
            ))
            .await
            .map_err(AppError::internal)?;
        if exists.is_some() {
            return Ok(());
        }
    }
    conn.execute_unprepared(&sql).await.map_err(|e| AppError::bad_request(format!("cannot create {name}: {e}")))?;
    Ok(())
}

async fn try_url(req: &DbReq) -> Result<Tested, AppError> {
    let url = check_url(&req.url)?;
    if req.create && url.scheme() != "sqlite" {
        create_database(&url).await?;
    }
    if url.scheme() == "sqlite" {
        // SQLite creates the file, not its folder.
        let file = req.url.trim().trim_start_matches("sqlite://").split('?').next().unwrap_or_default();
        if let Some(dir) = std::path::Path::new(file).parent().filter(|d| !d.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(dir)
                .await
                .map_err(|e| AppError::bad_request(format!("{}: {e}", dir.display())))?;
        }
    }
    let conn = connect(url.as_str()).await?;
    let backend = conn.get_database_backend();
    let sql = match backend {
        DatabaseBackend::Sqlite => "SELECT sqlite_version() AS v",
        _ => "SELECT version() AS v",
    };
    let row = conn.query_one_raw(sea_orm::Statement::from_string(backend, sql)).await.map_err(AppError::internal)?;
    let version = row.and_then(|r| r.try_get::<String>("", "v").ok()).unwrap_or_default();
    let _ = conn.close().await;
    Ok(Tested { backend: backend_name(backend).into(), version })
}

fn check_token(s: &DbSetup, given: &str) -> Result<(), AppError> {
    match s.token.as_deref() {
        Some(expected) if !crate::api::setup::same(given.trim(), expected) => {
            Err(AppError::Forbidden("wrong setup token: see the server log or SETUP_TOKEN".into()))
        }
        _ => Ok(()),
    }
}

async fn test(State(s): State<DbSetup>, Json(req): Json<DbReq>) -> ApiResult<Tested> {
    // Testing reaches out to other hosts: only for whoever holds the token.
    check_token(&s, &req.token)?;
    ok(try_url(&DbReq { create: false, ..req }).await?)
}

async fn save(State(s): State<DbSetup>, Json(req): Json<DbReq>) -> ApiResult<Tested> {
    check_token(&s, &req.token)?;
    let mut done = s.done.lock().await;
    if done.is_none() {
        return Err(AppError::Conflict("a database has already been chosen".into()));
    }
    let tested = try_url(&req).await?;
    let url = req.url.trim().to_owned();
    if let Some(dir) = s.file.parent().filter(|d| !d.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(dir).await.map_err(AppError::internal)?;
    }
    tokio::fs::write(&s.file, format!("{url}\n")).await.map_err(AppError::internal)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tokio::fs::set_permissions(&s.file, std::fs::Permissions::from_mode(0o600)).await;
    }
    if let Some(tx) = done.take() {
        let _ = tx.send(url);
    }
    tracing::info!(file = %s.file.display(), backend = tested.backend, "database chosen in the browser; starting");
    ok(tested)
}
