//! Operation and error logs, dashboard figures.

use axum::http::{Method, StatusCode};
use rusteck_server::{auth::Jwt, build_app_with};
use serde_json::{Value, json};

use crate::common::*;

#[tokio::test]
async fn writes_are_logged_with_full_path() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    call(&app, Method::POST, "/api/apis/sync", Some(&admin), None).await;
    // The log is written by a spawned task; wait until it shows up (MySQL CI can be slower).
    let first = {
        let mut last = serde_json::Value::Null;
        for _ in 0..20 {
            logs_written().await;
            let (_, logs) = call(&app, Method::GET, "/api/operation-logs", Some(&admin), None).await;
            last = logs["data"]["list"].as_array().and_then(|l| l.first()).cloned().unwrap_or(Value::Null);
            if last["path"] == "/api/apis/sync" {
                break;
            }
        }
        last
    };
    assert_eq!((first["method"].as_str(), first["path"].as_str()), (Some("POST"), Some("/api/apis/sync")));
}

#[tokio::test]
async fn dashboard_activity_counts_today() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    // One failed write (duplicate username) and one successful write, both logged today.
    call(&app, Method::POST, "/api/users", Some(&admin), Some(json!({"username": "admin", "password": "12345678"})))
        .await;
    call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "zed", "password": "12345678", "nickname": ""})),
    )
    .await;
    // Operation logs are async; MySQL CI can lag behind a single 300ms wait.
    let body = {
        let mut last = Value::Null;
        for _ in 0..20 {
            logs_written().await;
            let (status, body) = call(&app, Method::GET, "/api/dashboard/activity?days=7", Some(&admin), None).await;
            assert_eq!(status, StatusCode::OK);
            last = body;
            let today = &last["data"]["days"].as_array().unwrap()[6];
            if today["success"] == 1 && today["error"] == 1 {
                break;
            }
        }
        last
    };
    let days = body["data"]["days"].as_array().unwrap();
    assert_eq!(days.len(), 7);
    let today = &days[6];
    assert_eq!((today["success"].as_u64(), today["error"].as_u64()), (Some(1), Some(1)), "{body}");
    assert_eq!(body["data"]["recent"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn operation_log_keeps_bodies_without_secrets() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = json!({"username": "eve", "password": "s3cret-pass", "nickname": "Eve"});
    call(&app, Method::POST, "/api/users", Some(&admin), Some(body)).await;
    logs_written().await;
    let (_, logs) = call(&app, Method::GET, "/api/operation-logs", Some(&admin), None).await;
    let entry = &logs["data"]["list"][0];
    let request = entry["request_body"].as_str().unwrap();
    assert!(request.contains("eve") && !request.contains("s3cret-pass"), "{request}");
    assert!(entry["response_body"].as_str().unwrap().contains("\"code\":0"));
}

#[tokio::test]
async fn server_errors_are_recorded_without_leaking_details() {
    use sea_orm::ConnectionTrait;
    let db = test_db().await;
    let app = build_app_with(db.clone(), Jwt::new("test-secret", 1), test_settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    // Break one table so its list fails inside the database.
    db.execute_unprepared("DROP TABLE sys_params").await.unwrap();
    let (status, body) = call(&app, Method::GET, "/api/params", Some(&admin), None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["msg"], "internal server error", "the caller sees no detail");
    logs_written().await;

    let (_, logs) = call(&app, Method::GET, "/api/error-logs?status=open", Some(&admin), None).await;
    let log = &logs["data"]["list"][0];
    assert_eq!(logs["data"]["total"], 1, "{logs}");
    assert_eq!(log["level"], "error");
    assert_eq!(log["method"], "GET");
    assert_eq!(log["path"], "/api/params");
    assert_eq!(log["username"], "admin");
    assert!(log["message"].as_str().unwrap().to_lowercase().contains("sys_params"), "{log}");

    let id = log["id"].as_i64().unwrap();
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/api/error-logs/{id}"),
        Some(&admin),
        Some(json!({"resolved": true, "note": "restored from backup"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, open) = call(&app, Method::GET, "/api/error-logs?status=open", Some(&admin), None).await;
    assert_eq!(open["data"]["total"], 0);
    let (_, done) = call(&app, Method::GET, "/api/error-logs?status=resolved", Some(&admin), None).await;
    assert_eq!(done["data"]["list"][0]["note"], "restored from backup");
}
