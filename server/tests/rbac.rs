//! End-to-end checks of login, the permission layer and the admin APIs, against
//! an in-memory SQLite database seeded exactly as a fresh install.

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rusteck_server::{auth::Jwt, build_app};
use sea_orm::Database;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn app() -> Router {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    build_app(db, Jwt::new("test-secret", 1)).await.unwrap()
}

async fn call(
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

async fn login(app: &Router, username: &str) -> String {
    let (status, body) =
        call(app, Method::POST, "/api/auth/login", None, Some(json!({"username": username, "password": "123456"})))
            .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["data"]["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn login_rejects_bad_password_and_missing_token() {
    let app = app().await;
    let (status, _) =
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "admin", "password": "nope"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&app, Method::GET, "/api/users", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, Method::GET, "/api/users", Some("garbage"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(&app, Method::GET, "/api/no-such-route", None, None).await;
    assert_eq!((status, body["code"].as_u64()), (StatusCode::NOT_FOUND, Some(404)));
}

#[tokio::test]
async fn admin_sees_everything_demo_only_basic_menus() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;

    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert_eq!(me["data"]["is_admin"], true);

    let (_, menus) = call(&app, Method::GET, "/api/auth/menus", Some(&demo), None).await;
    let titles: Vec<&str> = menus["data"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Dashboard", "Profile"]);

    let (status, _) = call(&app, Method::GET, "/api/users", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn granting_an_api_opens_exactly_that_route() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;

    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let user_role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let list_users = apis["data"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["path"] == "/api/users" && a["method"] == "GET")
        .unwrap()["id"]
        .clone();

    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/api/roles/{user_role}/apis"),
        Some(&admin),
        Some(json!({"ids": [list_users]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::OK);
    // Same path, other method: still refused (matched by route template + method).
    let (status, _) = call(&app, Method::DELETE, "/api/users/1", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn guards_on_users_roles_and_menus() {
    let app = app().await;
    let admin = login(&app, "admin").await;

    let (status, _) = call(&app, Method::DELETE, "/api/users/1", Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "cannot delete yourself");

    let new_user = json!({"username": "tom", "password": "123456", "nickname": ""});
    let (status, _) = call(&app, Method::POST, "/api/users", Some(&admin), Some(new_user.clone())).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::POST, "/api/users", Some(&admin), Some(new_user)).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let admin_role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "admin").unwrap()["id"].clone();
    let (status, _) = call(&app, Method::DELETE, &format!("/api/roles/{admin_role}"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "admin role is protected");

    // Moving "System" under its own child would create a cycle.
    let (_, tree) = call(&app, Method::GET, "/api/menus", Some(&admin), None).await;
    let system = tree["data"].as_array().unwrap().iter().find(|m| m["title"] == "System").unwrap().clone();
    let child = system["children"][0]["id"].clone();
    let body = json!({"parent_id": child, "title": "System", "path": "/system", "sort": 10, "hidden": false});
    let (status, _) = call(&app, Method::PUT, &format!("/api/menus/{}", system["id"]), Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn writes_are_logged_with_full_path() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    call(&app, Method::POST, "/api/apis/sync", Some(&admin), None).await;
    // The log is written by a spawned task; give it a moment.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let (_, logs) = call(&app, Method::GET, "/api/operation-logs", Some(&admin), None).await;
    let first = &logs["data"]["list"][0];
    assert_eq!((first["method"].as_str(), first["path"].as_str()), (Some("POST"), Some("/api/apis/sync")));
}
