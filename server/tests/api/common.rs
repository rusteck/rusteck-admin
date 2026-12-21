//! Shared by every test: a seeded app on its own database, and requests against it.

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rusteck_server::{Settings, auth::Jwt, build_app_with};
use sea_orm::Database;
use serde_json::{Value, json};
use tower::ServiceExt;

/// Quiet defaults for API tests: no queue workers, setup already completed so login works.
pub fn test_settings() -> Settings {
    Settings { queue_workers: 0, complete_setup: true, ..Settings::default() }
}

/// Same as [`test_settings`], but with background workers (exports, mailed password resets, …).
pub fn test_settings_with_queue() -> Settings {
    Settings { queue_workers: 2, complete_setup: true, ..Settings::default() }
}

/// First-run wizard still pending (login must be refused).
pub fn test_settings_pending_setup() -> Settings {
    Settings { queue_workers: 0, complete_setup: false, ..Settings::default() }
}

/// In-memory SQLite, or a fresh database on the server `TEST_DATABASE_URL` points at
/// (`postgres://…/postgres`, `mysql://…/mysql`); databases are named `rusteck_t_*`.
pub async fn test_db() -> sea_orm::DatabaseConnection {
    use sea_orm::{ConnectOptions, ConnectionTrait};
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        return Database::connect("sqlite::memory:").await.unwrap();
    };
    // One CREATE DATABASE at a time: parallel connects to the admin DB stampede easily.
    static CREATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let name = format!("rusteck_t_{}", uuid::Uuid::new_v4().simple());
    let _guard = CREATE.lock().await;
    let mut admin = ConnectOptions::new(&url);
    admin.max_connections(1).connect_timeout(std::time::Duration::from_secs(10));
    let server = Database::connect(admin).await.unwrap();
    server.execute_unprepared(&format!("CREATE DATABASE {name}")).await.unwrap();
    reap_finished_tests(&server).await;
    server.close().await.unwrap();
    drop(_guard);
    let (base, _) = url.rsplit_once('/').unwrap();
    // Small pools: most tests are sequential per app; workers share this pool when enabled.
    let mut opts = ConnectOptions::new(format!("{base}/{name}"));
    opts.max_connections(2).connect_timeout(std::time::Duration::from_secs(10));
    Database::connect(opts).await.unwrap()
}

/// A finished test's app is never dropped (its state holds the router, which holds the state), so
/// its pooled connections stay open until the test binary exits. Postgres allows 100 connections,
/// fewer than there are tests, so connections to test databases idle for 30 seconds are
/// closed here. A test still running just reconnects: the pool checks a connection before use.
async fn reap_finished_tests(server: &sea_orm::DatabaseConnection) {
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    let idle = match server.get_database_backend() {
        DbBackend::Postgres => {
            "SELECT pg_terminate_backend(pid)::text AS id FROM pg_stat_activity \
             WHERE datname LIKE 'rusteck\\_t\\_%' AND state = 'idle' AND state_change < now() - interval '30 seconds'"
        }
        DbBackend::MySql => {
            "SELECT CAST(id AS CHAR) AS id FROM information_schema.processlist \
             WHERE db LIKE 'rusteck\\_t\\_%' AND command = 'Sleep' AND time > 30"
        }
        _ => return,
    };
    let Ok(rows) = server.query_all_raw(Statement::from_string(server.get_database_backend(), idle)).await else {
        return;
    };
    if server.get_database_backend() == DbBackend::MySql {
        for row in rows {
            if let Ok(id) = row.try_get::<String>("", "id") {
                let _ = server.execute_unprepared(&format!("KILL {}", id.parse::<u64>().unwrap_or(0))).await;
            }
        }
    }
}

/// Operation logs are written in the background, after the response.
pub async fn logs_written() {
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
}

pub async fn app() -> Router {
    let db = test_db().await;
    build_app_with(db, Jwt::new("test-secret", 1), test_settings()).await.unwrap()
}

pub async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Password for users the tests create (the seeded `admin` and `demo` keep `123456`).
pub const USER_PASSWORD: &str = "12345678";

pub async fn login(app: &Router, username: &str) -> String {
    let password = if matches!(username, "admin" | "demo") { "123456" } else { USER_PASSWORD };
    let (status, body) =
        call(app, Method::POST, "/api/auth/login", None, Some(json!({"username": username, "password": password})))
            .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["data"]["token"].as_str().unwrap().to_string()
}

pub async fn upload(app: &Router, uri: &str, token: &str, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let boundary = "rusteck-test-boundary";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let req = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

pub async fn api_id(app: &Router, admin: &str, method: &str, path: &str) -> Value {
    let (_, apis) = call(app, Method::GET, "/api/apis?page_size=500", Some(admin), None).await;
    apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == path && a["method"] == method).unwrap()["id"]
        .clone()
}

pub async fn role_id(app: &Router, admin: &str, code: &str) -> Value {
    let (_, roles) = call(app, Method::GET, "/api/roles", Some(admin), None).await;
    roles["data"].as_array().unwrap().iter().find(|r| r["code"] == code).unwrap()["id"].clone()
}

pub async fn download(app: &Router, uri: &str, token: &str) -> (StatusCode, Vec<u8>) {
    let req = Request::get(uri).header(header::AUTHORIZATION, format!("Bearer {token}")).body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    (res.status(), res.into_body().collect().await.unwrap().to_bytes().to_vec())
}

pub async fn raw(app: &Router, method: Method, uri: &str, token: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    (res.status(), res.into_body().collect().await.unwrap().to_bytes().to_vec())
}
