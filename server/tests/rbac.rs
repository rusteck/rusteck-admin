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

/// In-memory SQLite, or a fresh database on the server `TEST_DATABASE_URL` points at
/// (`postgres://…/postgres`, `mysql://…/mysql`); databases are named `rusteck_t_*`.
async fn test_db() -> sea_orm::DatabaseConnection {
    use sea_orm::{ConnectOptions, ConnectionTrait};
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        return Database::connect("sqlite::memory:").await.unwrap();
    };
    let name = format!("rusteck_t_{}", uuid::Uuid::new_v4().simple());
    let server = Database::connect(ConnectOptions::new(&url).max_connections(1).to_owned()).await.unwrap();
    server.execute_unprepared(&format!("CREATE DATABASE {name}")).await.unwrap();
    server.close().await.unwrap();
    let (base, _) = url.rsplit_once('/').unwrap();
    Database::connect(ConnectOptions::new(format!("{base}/{name}")).max_connections(4).to_owned()).await.unwrap()
}

/// Operation logs are written in the background, after the response.
async fn logs_written() {
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
}

async fn app() -> Router {
    let db = test_db().await;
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
    let system = tree["data"].as_array().unwrap().iter().find(|m| m["path"] == "/system").unwrap().clone();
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

#[tokio::test]
async fn batch_user_status_and_delete() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, created) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "amy", "password": "123456", "nickname": ""})),
    )
    .await;
    let amy = created["data"].as_i64().unwrap();

    let (status, _) =
        call(&app, Method::PUT, "/api/users/status", Some(&admin), Some(json!({"ids": [1], "enabled": false}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "cannot disable yourself");

    let (status, body) =
        call(&app, Method::PUT, "/api/users/status", Some(&admin), Some(json!({"ids": [amy], "enabled": false}))).await;
    assert_eq!((status, body["data"].as_u64()), (StatusCode::OK, Some(1)));
    let (_, list) = call(&app, Method::GET, "/api/users?enabled=false", Some(&admin), None).await;
    assert_eq!(list["data"]["total"], 1);

    let (status, _) = call(&app, Method::DELETE, "/api/users", Some(&admin), Some(json!({"ids": [1, amy]}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "batch delete refuses your own account");
    let (status, body) = call(&app, Method::DELETE, "/api/users", Some(&admin), Some(json!({"ids": [amy]}))).await;
    assert_eq!((status, body["data"].as_u64()), (StatusCode::OK, Some(1)));
}

#[tokio::test]
async fn users_filter_by_role() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let user_role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    let (_, list) = call(&app, Method::GET, &format!("/api/users?role_id={user_role}"), Some(&admin), None).await;
    let names: Vec<&str> =
        list["data"]["list"].as_array().unwrap().iter().map(|u| u["username"].as_str().unwrap()).collect();
    assert_eq!(names, ["demo"]);
}

#[tokio::test]
async fn dashboard_activity_counts_today() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    // One failed write (duplicate username) and one successful write, both logged today.
    call(&app, Method::POST, "/api/users", Some(&admin), Some(json!({"username": "admin", "password": "123456"})))
        .await;
    call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "zed", "password": "123456", "nickname": ""})),
    )
    .await;
    logs_written().await;
    let (status, body) = call(&app, Method::GET, "/api/dashboard/activity?days=7", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    let days = body["data"]["days"].as_array().unwrap();
    assert_eq!(days.len(), 7);
    let today = &days[6];
    assert_eq!((today["success"].as_u64(), today["error"].as_u64()), (Some(1), Some(1)));
    assert_eq!(body["data"]["recent"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn button_permissions_follow_role_grants() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert!(me["data"]["permissions"].as_array().unwrap().iter().any(|p| p == "system:user:create"));

    let demo = login(&app, "demo").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;
    assert_eq!(me["data"]["permissions"], json!([]));

    // Find the "create user" button and grant it (plus the basic menus) to the user role.
    let (_, tree) = call(&app, Method::GET, "/api/menus", Some(&admin), None).await;
    fn walk(nodes: &Value, out: &mut Vec<Value>) {
        for n in nodes.as_array().unwrap() {
            out.push(n.clone());
            walk(&n["children"], out);
        }
    }
    let mut all = Vec::new();
    walk(&tree["data"], &mut all);
    let button = all.iter().find(|m| m["permission"] == "system:user:create").unwrap()["id"].clone();
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    let (_, current) = call(&app, Method::GET, &format!("/api/roles/{role}/menus"), Some(&admin), None).await;
    let mut ids: Vec<Value> = current["data"].as_array().unwrap().clone();
    ids.push(button);
    let (status, _) =
        call(&app, Method::PUT, &format!("/api/roles/{role}/menus"), Some(&admin), Some(json!({"ids": ids}))).await;
    assert_eq!(status, StatusCode::OK);

    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;
    assert_eq!(me["data"]["permissions"], json!(["system:user:create"]));
    // Buttons never show up as navigation.
    let (_, menus) = call(&app, Method::GET, "/api/auth/menus", Some(&demo), None).await;
    let mut nav = Vec::new();
    walk(&menus["data"], &mut nav);
    assert!(nav.iter().all(|m| m["permission"].is_null()));
}

#[tokio::test]
async fn buttons_need_a_parent_and_unique_code() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = |parent: i64| json!({"parent_id": parent, "title": "Print", "path": "", "sort": 1, "hidden": false, "permission": "system:user:print"});
    let (status, _) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(body(0))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(body(3))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(body(3))).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn server_monitor_is_permission_checked() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (status, body) = call(&app, Method::GET, "/api/system/server", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["data"]["cpu"]["cores"].as_u64().unwrap() > 0);
    assert!(body["data"]["memory"]["total"].as_u64().unwrap() > 0);
    let backend = std::env::var("TEST_DATABASE_URL")
        .map_or("Sqlite", |u| if u.starts_with("mysql") { "MySql" } else { "Postgres" });
    assert_eq!(body["data"]["process"]["database"], backend);

    let demo = login(&app, "demo").await;
    let (status, _) = call(&app, Method::GET, "/api/system/server", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn captcha_after_three_failures() {
    let app = app().await;
    let bad = json!({"username": "demo", "password": "wrong"});
    for _ in 0..3 {
        let (status, _) = call(&app, Method::POST, "/api/auth/login", None, Some(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    // Now even the right password needs a captcha.
    let good = json!({"username": "demo", "password": "123456"});
    let (status, body) = call(&app, Method::POST, "/api/auth/login", None, Some(good)).await;
    assert_eq!((status, body["msg"].as_str()), (StatusCode::PRECONDITION_REQUIRED, Some("captcha required")));
    let (status, body) = call(&app, Method::GET, "/api/auth/captcha", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["data"]["image"].as_str().unwrap().starts_with("data:image/png;base64,"));
    let wrong = json!({"username": "demo", "password": "123456", "captcha_id": body["data"]["id"], "captcha": "zzzz"});
    let (status, body) = call(&app, Method::POST, "/api/auth/login", None, Some(wrong)).await;
    assert_eq!((status, body["msg"].as_str()), (StatusCode::PRECONDITION_REQUIRED, Some("wrong captcha")));

    // Other usernames are unaffected.
    login(&app, "admin").await;

    let admin = login(&app, "admin").await;
    let (_, logs) = call(&app, Method::GET, "/api/login-logs?result=error", Some(&admin), None).await;
    assert_eq!(logs["data"]["total"], 5);
}

#[tokio::test]
async fn logout_and_password_change_end_sessions() {
    let app = app().await;
    let first = login(&app, "demo").await;
    let second = login(&app, "demo").await;
    let (status, _) = call(&app, Method::POST, "/api/auth/logout", Some(&first), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::GET, "/api/auth/me", Some(&first), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "logged-out token is dead");
    let (status, _) = call(&app, Method::GET, "/api/auth/me", Some(&second), None).await;
    assert_eq!(status, StatusCode::OK, "other sessions live on");

    let change = json!({"old_password": "123456", "new_password": "654321"});
    let (status, _) = call(&app, Method::PUT, "/api/auth/password", Some(&second), Some(change)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::GET, "/api/auth/me", Some(&second), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "a password change ends every session");
}

#[tokio::test]
async fn permission_changes_apply_immediately_despite_cache() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let id = apis["data"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["path"] == "/api/users" && a["method"] == "GET")
        .unwrap()["id"]
        .clone();
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    call(&app, Method::PUT, &format!("/api/roles/{role}/apis"), Some(&admin), Some(json!({"ids": [id]}))).await;
    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn lockout_after_max_failures() {
    let db = test_db().await;
    let security = rusteck_server::security::Security {
        captcha_after_failures: None,
        max_login_failures: 3,
        ..Default::default()
    };
    let app = rusteck_server::build_app_with(
        db,
        Jwt::new("test-secret", 1),
        rusteck_server::Settings { security, ..Default::default() },
    )
    .await
    .unwrap();
    for _ in 0..3 {
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "demo", "password": "x"}))).await;
    }
    let (status, _) =
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "demo", "password": "123456"})))
            .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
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
async fn dictionaries_and_public_params() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    // Any signed-in user can read options; only granted roles can manage them.
    let (status, body) = call(&app, Method::GET, "/api/dict-options/gender", Some(&demo), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"].as_array().unwrap().len(), 3);
    let (status, _) = call(&app, Method::GET, "/api/dicts", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (_, dicts) = call(&app, Method::GET, "/api/dicts", Some(&admin), None).await;
    let gender = dicts["data"].as_array().unwrap().iter().find(|d| d["code"] == "gender").unwrap()["id"].clone();
    let item = json!({"label": "Other", "value": "1", "sort": 9, "enabled": true});
    let (status, _) = call(&app, Method::POST, &format!("/api/dicts/{gender}/items"), Some(&admin), Some(item)).await;
    assert_eq!(status, StatusCode::CONFLICT, "values are unique per dictionary");

    let (status, site) = call(&app, Method::GET, "/api/site", None, None).await;
    assert_eq!((status, site["data"]["site.name"].as_str()), (StatusCode::OK, Some("rusteck")));
}

async fn upload(app: &Router, uri: &str, token: &str, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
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

#[tokio::test]
async fn files_upload_serve_and_delete() {
    let dir = std::env::temp_dir().join(format!("rusteck-test-{}", std::process::id()));
    let settings = rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::new(dir.clone(), 1024),
        ..Default::default()
    };
    let db = test_db().await;
    let app = rusteck_server::build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;

    let (status, body) = upload(&app, "/api/files", &admin, "../evil.html", b"<script>").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = upload(&app, "/api/files", &admin, "big.png", &[0u8; 2048]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "over the size limit");

    let (status, body) = upload(&app, "/api/files", &admin, "dir/photo.PNG", b"\x89PNG fake").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let file = &body["data"][0];
    assert_eq!((file["name"].as_str(), file["kind"].as_str()), (Some("photo.PNG"), Some("image")));
    let url = file["url"].as_str().unwrap().to_owned();
    let res = app.clone().oneshot(Request::get(&url).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");

    // Avatars: images only, and they land on the caller's profile.
    let demo = login(&app, "demo").await;
    let (status, _) = upload(&app, "/api/auth/avatar", &demo, "notes.txt", b"hi").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = upload(&app, "/api/auth/avatar", &demo, "me.jpg", b"jpeg").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;
    assert_eq!(me["data"]["avatar"], body["data"]);

    let (status, _) = call(&app, Method::DELETE, "/api/files", Some(&admin), Some(json!({"ids": [file["id"]]}))).await;
    assert_eq!(status, StatusCode::OK);
    let res = app.clone().oneshot(Request::get(&url).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(dir);
}

async fn api_id(app: &Router, admin: &str, method: &str, path: &str) -> Value {
    let (_, apis) = call(app, Method::GET, "/api/apis?page_size=500", Some(admin), None).await;
    apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == path && a["method"] == method).unwrap()["id"]
        .clone()
}

async fn role_id(app: &Router, admin: &str, code: &str) -> Value {
    let (_, roles) = call(app, Method::GET, "/api/roles", Some(admin), None).await;
    roles["data"].as_array().unwrap().iter().find(|r| r["code"] == code).unwrap()["id"].clone()
}

#[tokio::test]
async fn data_scope_limits_lists_and_writes() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let user_role = role_id(&app, &admin, "user").await;
    let list = api_id(&app, &admin, "GET", "/api/users").await;
    let reset = api_id(&app, &admin, "PUT", "/api/users/{id}/password").await;
    call(&app, Method::PUT, &format!("/api/roles/{user_role}/apis"), Some(&admin), Some(json!({"ids": [list, reset]})))
        .await;
    let demo = login(&app, "demo").await;
    let (_, all) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert!(all["data"]["total"].as_u64().unwrap() >= 2, "scope all sees everyone");

    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/api/roles/{user_role}/data-scope"),
        Some(&admin),
        Some(json!({"scope": "self"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, own) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(own["data"]["total"], 1);
    assert_eq!(own["data"]["list"][0]["username"], "demo");
    let (status, _) =
        call(&app, Method::PUT, "/api/users/1/password", Some(&demo), Some(json!({"password": "hijacked"}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "writes outside the scope are refused");

    // `roles`: users holding the chosen roles, plus oneself.
    let admin_role = role_id(&app, &admin, "admin").await;
    let body = json!({"scope": "roles", "role_ids": [admin_role]});
    call(&app, Method::PUT, &format!("/api/roles/{user_role}/data-scope"), Some(&admin), Some(body)).await;
    let (_, scoped) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    let names: Vec<&str> =
        scoped["data"]["list"].as_array().unwrap().iter().map(|u| u["username"].as_str().unwrap()).collect();
    assert_eq!(names, ["admin", "demo"]);
}

#[tokio::test]
async fn switching_roles_narrows_permissions() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let user_role = role_id(&app, &admin, "user").await;
    let admin_role = role_id(&app, &admin, "admin").await;
    // Give admin the plain user role too.
    let body =
        json!({"username": "admin", "nickname": "Administrator", "enabled": true, "role_ids": [admin_role, user_role]});
    let (status, b) = call(&app, Method::PUT, "/api/users/1", Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{b}");

    let (status, _) = call(&app, Method::PUT, "/api/auth/role", Some(&admin), Some(json!({"role_id": 999}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    call(&app, Method::PUT, "/api/auth/role", Some(&admin), Some(json!({"role_id": user_role}))).await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert_eq!((me["data"]["is_admin"].as_bool(), me["data"]["active_role_id"].clone()), (Some(false), user_role));
    let (status, _) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "acting as a plain user");

    call(&app, Method::PUT, "/api/auth/role", Some(&admin), Some(json!({"role_id": null}))).await;
    let (status, _) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn menu_links_are_validated() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let base = json!({"parent_id": 0, "title": "Docs", "path": "/docs", "sort": 1, "hidden": false});
    let with = |extra: Value| {
        let mut m = base.clone();
        m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        m
    };
    let (status, _) =
        call(&app, Method::POST, "/api/menus", Some(&admin), Some(with(json!({"link": "javascript:alert(1)"})))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) =
        call(&app, Method::POST, "/api/menus", Some(&admin), Some(with(json!({"link": "//evil.example"})))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let menu = with(json!({"link": "https://example.com", "embed": true, "component": "dashboard", "query": "?a=1"}));
    let (status, body) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(menu)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, menus) = call(&app, Method::GET, "/api/auth/menus", Some(&admin), None).await;
    let docs = menus["data"].as_array().unwrap().iter().find(|m| m["path"] == "/docs").unwrap();
    assert_eq!(
        (docs["component"].clone(), docs["embed"].clone(), docs["query"].clone()),
        (Value::Null, json!(true), json!("a=1"))
    );
    // Seeded examples of both link kinds.
    let dev = menus["data"].as_array().unwrap().iter().find(|m| m["path"] == "/dev").unwrap();
    assert!(dev["children"].as_array().unwrap().iter().any(|m| m["path"] == "/system/api-docs" && m["embed"] == true));
}

async fn download(app: &Router, uri: &str, token: &str) -> (StatusCode, Vec<u8>) {
    let req = Request::get(uri).header(header::AUTHORIZATION, format!("Bearer {token}")).body(Body::empty()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    (res.status(), res.into_body().collect().await.unwrap().to_bytes().to_vec())
}

#[tokio::test]
async fn users_export_and_import() {
    use rusteck_server::excel;
    let app = app().await;
    let admin = login(&app, "admin").await;

    let (status, bytes) = download(&app, "/api/users/export?keyword=demo", &admin).await;
    assert_eq!(status, StatusCode::OK);
    let rows = excel::read_rows(&bytes).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0]["username"].as_str(), rows[0]["roles"].as_str()), ("demo", "user"));

    let sheet = excel::workbook(
        "users",
        &["username", "nickname", "roles", "password", "enabled"],
        vec![
            vec!["imported".into(), "Imported".into(), "user".into(), "secret-123".into(), "no".into()],
            vec!["demo".into(), "".into(), "".into(), "secret-123".into(), "".into()],
            vec!["weak".into(), "".into(), "".into(), "123".into(), "".into()],
            vec!["badrole".into(), "".into(), "nope".into(), "secret-123".into(), "".into()],
        ],
    )
    .unwrap();
    let (status, body) = upload(&app, "/api/users/import", &admin, "users.xlsx", &sheet).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!((body["data"]["created"].clone(), body["data"]["skipped"].clone()), (json!(1), json!(1)));
    let errors: Vec<u64> =
        body["data"]["errors"].as_array().unwrap().iter().map(|e| e["row"].as_u64().unwrap()).collect();
    assert_eq!(errors, [4, 5]);

    let (_, users) = call(&app, Method::GET, "/api/users?keyword=imported", Some(&admin), None).await;
    let u = &users["data"]["list"][0];
    assert_eq!((u["enabled"].as_bool(), u["roles"][0]["code"].as_str()), (Some(false), Some("user")));
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"username": "imported", "password": "secret-123"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "imported as disabled");

    logs_written().await;
    let (status, bytes) = download(&app, "/api/operation-logs/export", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!excel::read_rows(&bytes).unwrap().is_empty());
}

#[tokio::test]
async fn jobs_validate_run_and_record() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, jobs) = call(&app, Method::GET, "/api/jobs", Some(&admin), None).await;
    let seeded: Vec<&str> = jobs["data"].as_array().unwrap().iter().map(|j| j["handler"].as_str().unwrap()).collect();
    assert!(seeded.contains(&"clean_revoked_tokens"), "{seeded:?}");

    let job = |cron: &str, args: &str| json!({"name": "t", "handler": "clean_operation_logs", "cron": cron, "args": args, "enabled": true});
    let (status, _) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job("nope", "{}"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job("0 3 * * *", "[1]"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut unknown = job("0 3 * * *", "");
    unknown["handler"] = json!("rm_rf");
    let (status, _) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(unknown)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) =
        call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job("0 3 * * *", r#"{"keep_days": 0}"#))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let id = body["data"].clone();
    let (_, run) = call(&app, Method::POST, &format!("/api/jobs/{id}/run"), Some(&admin), None).await;
    assert_eq!((run["data"]["success"].as_bool(), run["data"]["trigger"].as_str()), (Some(false), Some("manual")));
    let fixed = job("0 3 * * *", r#"{"keep_days": 30}"#);
    call(&app, Method::PUT, &format!("/api/jobs/{id}"), Some(&admin), Some(fixed)).await;
    let (_, run) = call(&app, Method::POST, &format!("/api/jobs/{id}/run"), Some(&admin), None).await;
    assert_eq!(run["data"]["success"], true, "{run}");
    let (_, logs) = call(&app, Method::GET, &format!("/api/jobs/{id}/logs"), Some(&admin), None).await;
    assert_eq!(logs["data"]["total"], 2);

    let (status, preview) =
        call(&app, Method::GET, "/api/jobs/cron-preview?cron=0%203%20*%20*%20*", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["data"]["next"].as_array().unwrap().len(), 5);
}

#[tokio::test]
async fn scheduler_runs_due_jobs() {
    let db = test_db().await;
    let settings = rusteck_server::Settings { scheduler: true, ..Default::default() };
    let app = rusteck_server::build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let every_second =
        json!({"name": "tick", "handler": "clean_revoked_tokens", "cron": "* * * * * *", "enabled": true});
    let (_, body) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(every_second)).await;
    let id = body["data"].clone();
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let (_, logs) = call(&app, Method::GET, &format!("/api/jobs/{id}/logs"), Some(&admin), None).await;
    let total = logs["data"]["total"].as_u64().unwrap();
    assert!((1..=3).contains(&total), "ran {total} times");
    assert_eq!(logs["data"]["list"][0]["trigger"], "schedule");
}

#[tokio::test]
async fn notice_plugin_plugs_into_every_extension_point() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;

    let (_, plugins) = call(&app, Method::GET, "/api/plugins", Some(&admin), None).await;
    let notice = &plugins["data"][0];
    assert_eq!(notice["name"], "notice");
    assert_eq!(notice["jobs"], json!(["notice_expire"]));
    // Its protected routes are registered for permission assignment like any other.
    let (_, apis) = call(&app, Method::GET, "/api/apis?keyword=notice", Some(&admin), None).await;
    assert!(apis["data"]["total"].as_u64().unwrap() >= 4);
    let (_, handlers) = call(&app, Method::GET, "/api/jobs/handlers", Some(&admin), None).await;
    assert!(handlers["data"].as_array().unwrap().iter().any(|h| h["key"] == "notice_expire"));

    // Seeded welcome notice: visible to any signed-in user; managing needs a grant.
    let (status, active) = call(&app, Method::GET, "/api/plugins/notice/active", Some(&demo), None).await;
    assert_eq!((status, active["data"].as_array().unwrap().len()), (StatusCode::OK, 1));
    let (status, _) = call(&app, Method::GET, "/api/plugins/notice/notices", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let expired = json!({"title": "Old", "content": "", "level": "warning", "published": true, "expires_at": "2020-01-01T00:00:00Z"});
    let (status, _) = call(&app, Method::POST, "/api/plugins/notice/notices", Some(&admin), Some(expired)).await;
    assert_eq!(status, StatusCode::OK);
    let (_, active) = call(&app, Method::GET, "/api/plugins/notice/active", Some(&demo), None).await;
    assert_eq!(active["data"].as_array().unwrap().len(), 1, "expired notices are hidden");

    let job = json!({"name": "expire", "handler": "notice_expire", "cron": "*/5 * * * *", "enabled": false});
    let (_, id) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job)).await;
    let (_, run) = call(&app, Method::POST, &format!("/api/jobs/{}/run", id["data"]), Some(&admin), None).await;
    assert_eq!(run["data"]["message"], "unpublished 1 notices");
}

#[tokio::test]
async fn codegen_previews_writes_and_removes_plugins() {
    let root = std::env::temp_dir().join(format!("rusteck-codegen-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("server/src/plugins")).unwrap();
    let registry = "pub mod notice;\n// codegen:mods\n\nfn installed() {\n    vec![\n        Arc::new(notice::NoticePlugin),\n        // codegen:installed\n    ]\n}\n";
    std::fs::write(root.join("server/src/plugins/mod.rs"), registry).unwrap();
    let db = test_db().await;
    let settings = rusteck_server::Settings { codegen_root: Some(root.clone()), ..Default::default() };
    let app = rusteck_server::build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;

    let spec = |name: &str, field: &str| {
        json!({"name": name, "title": "图书", "fields": [
            {"name": field, "title": "书名", "kind": "string", "required": true, "searchable": true},
            {"name": "price", "title": "价格", "kind": "float"},
        ]})
    };
    for (bad, why) in [
        (spec("Book", "title"), "name"),
        (spec("book", "type"), "keyword field"),
        (spec("notice", "title"), "installed"),
    ] {
        let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(bad)).await;
        assert!(status.is_client_error(), "{why}");
    }
    let (status, files) =
        call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec("book", "title"))).await;
    assert_eq!(status, StatusCode::OK, "{files}");
    let module = files["data"][0]["content"].as_str().unwrap();
    assert!(module.contains("Column::Title.like(&kw)") && module.contains("\"图书\""), "{module}");
    let entity = files["data"][1]["content"].as_str().unwrap();
    assert!(entity.contains("pub price: Option<f64>") && !entity.contains(" Eq,"), "{entity}");

    // Filters, export and relations.
    let rich = |relation: &str| {
        json!({"name": "book", "title": "图书", "fields": [
            {"name": "title", "title": "书名", "kind": "string", "required": true, "searchable": true},
            {"name": "price", "title": "价格", "kind": "float", "filter": true},
            {"name": "in_stock", "title": "有货", "kind": "bool", "filter": true},
            {"name": "parent_id", "title": "上级", "kind": "big_int", "relation": relation, "filter": true},
            {"name": "released_at", "title": "上架", "kind": "date_time", "filter": true},
        ]})
    };
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(rich("nope"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "relation to an unknown plugin");
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(rich("notice"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "notice has no options endpoint");
    let mut text_filter = rich("book");
    text_filter["fields"][0]["kind"] = json!("text");
    text_filter["fields"][0]["filter"] = json!(true);
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(text_filter)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "long text cannot be a filter");
    let (status, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(rich("book"))).await;
    assert_eq!(status, StatusCode::OK, "{files}");
    let module = files["data"][0]["content"].as_str().unwrap();
    for want in [
        "pub price_from: Option<f64>",
        "Column::Price.lte(v)",
        "pub in_stock: Option<bool>",
        "pub parent_id: Option<i64>",
        "Column::ParentId.eq(v)",
        "async fn export(",
        "async fn options(",
        "label: r.title",
    ] {
        assert!(module.contains(want), "{want} missing in\n{module}");
    }
    let page = files["data"][2]["content"].as_str().unwrap();
    for want in ["<MoreFilters", "<RelationSelect", "filterParams(filters, [\"released_at\"])", "plugin:book:export"] {
        assert!(page.contains(want), "{want} missing in\n{page}");
    }

    let (status, body) =
        call(&app, Method::POST, "/api/codegen/write", Some(&admin), Some(spec("book", "title"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(root.join("web/src/pages/plugins/book/index.tsx").exists());
    let registry = std::fs::read_to_string(root.join("server/src/plugins/mod.rs")).unwrap();
    assert!(
        registry.contains("pub mod book;\n// codegen:mods") && registry.contains("Arc::new(book::BookPlugin),"),
        "{registry}"
    );
    let (status, _) = call(&app, Method::POST, "/api/codegen/write", Some(&admin), Some(spec("book", "title"))).await;
    assert_eq!(status, StatusCode::CONFLICT, "never overwrites");
    let (_, info) = call(&app, Method::GET, "/api/codegen", Some(&admin), None).await;
    assert_eq!(info["data"]["generated"], json!(["book"]));

    let (status, _) = call(&app, Method::DELETE, "/api/codegen/notice", Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "only generated plugins can be removed");
    let (status, _) = call(&app, Method::DELETE, "/api/codegen/book", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!root.join("server/src/plugins/book").exists());
    assert!(!std::fs::read_to_string(root.join("server/src/plugins/mod.rs")).unwrap().contains("book"));

    // Starting from an existing table.
    let (_, imported) = call(&app, Method::GET, "/api/codegen/tables/plugin_notices", Some(&admin), None).await;
    let spec = &imported["data"]["spec"];
    assert_eq!((spec["name"].as_str(), spec["timestamps"].as_bool()), (Some("notices"), Some(true)));
    let fields: Vec<&str> = spec["fields"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(fields, ["title", "content", "level", "published", "expires_at", "created_by"]);
    let (status, _) = call(&app, Method::GET, "/api/codegen/tables/nope", Some(&admin), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn setup_wizard_runs_once_and_replaces_defaults() {
    let app = app().await;
    let old = login(&app, "admin").await;
    let (_, status) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(status["data"]["required"], true);

    let req = |password: &str| json!({"site_name": "Acme Admin", "username": "root", "nickname": "Root", "password": password, "keep_demo": false});
    let (status, _) = call(&app, Method::POST, "/api/setup", None, Some(req("123456"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "weak password");
    let (status, body) = call(&app, Method::POST, "/api/setup", None, Some(req("correct horse"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = call(&app, Method::POST, "/api/setup", None, Some(req("another pass"))).await;
    assert_eq!(status, StatusCode::CONFLICT, "only once");

    let (_, status) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(status["data"]["required"], false);
    let (_, site) = call(&app, Method::GET, "/api/site", None, None).await;
    assert_eq!(site["data"]["site.name"], "Acme Admin");
    // The old session and the default credentials are gone; demo was dropped.
    let (status, _) = call(&app, Method::GET, "/api/auth/me", Some(&old), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for (user, pass) in [("admin", "123456"), ("demo", "123456")] {
        let (status, _) =
            call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": user, "password": pass}))).await;
        assert_ne!(status, StatusCode::OK, "{user}");
    }
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"username": "root", "password": "correct horse"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn setup_token_is_required_when_configured() {
    let settings = rusteck_server::Settings { setup_token: Some("s3t-up-t0ken".into()), ..Default::default() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let (_, status) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(status["data"]["token_required"], true);
    let req = |token: &str| {
        json!({"site_name": "Acme", "username": "root", "nickname": "", "password": "correct horse",
               "keep_demo": true, "token": token})
    };
    for wrong in ["", "s3t-up-t0keN", "s3t-up-t0ken-and-more"] {
        let (status, _) = call(&app, Method::POST, "/api/setup", None, Some(req(wrong))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{wrong:?}");
    }
    let (_, pending) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(pending["data"]["required"], true, "a wrong token changes nothing");
    let (status, body) = call(&app, Method::POST, "/api/setup", None, Some(req(" s3t-up-t0ken "))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn system_settings_apply_at_once_and_persist() {
    let dir = std::env::temp_dir().join(format!("rusteck-cfg-{}", uuid::Uuid::new_v4()));
    let settings = || rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::new(dir.clone(), 10 * 1024 * 1024),
        ..Default::default()
    };
    let db = test_db().await;
    let app = rusteck_server::build_app_with(db.clone(), Jwt::new("test-secret", 24), settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, cfg) = call(&app, Method::GET, "/api/system/config", Some(&admin), None).await;
    assert_eq!((cfg["data"]["session_hours"].as_i64(), cfg["data"]["upload_max_mb"].as_u64()), (Some(24), Some(10)));

    let mut next = cfg["data"].clone();
    next["session_hours"] = json!(0);
    let (status, _) = call(&app, Method::PUT, "/api/system/config", Some(&admin), Some(next.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    next["session_hours"] = json!(2);
    next["upload_max_mb"] = json!(1);
    next["captcha_after_failures"] = json!(0);
    let (status, body) = call(&app, Method::PUT, "/api/system/config", Some(&admin), Some(next.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, options) = call(&app, Method::GET, "/api/auth/options", None, None).await;
    assert_eq!(options["data"]["captcha_always"], true);
    let (status, _) =
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "admin", "password": "123456"})))
            .await;
    assert_eq!(status.as_u16(), 428, "captcha now always required");
    let (status, _) = upload(&app, "/api/files", &admin, "big.txt", &vec![b'x'; 1024 * 1024 + 1]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "1 MB limit applies at once");
    let (status, _) = upload(&app, "/api/files", &admin, "ok.txt", b"small").await;
    assert_eq!(status, StatusCode::OK);

    // A restart starts from the environment and then applies what was saved.
    let again = rusteck_server::build_app_with(db, Jwt::new("test-secret", 24), settings()).await.unwrap();
    let (_, cfg) = call(&again, Method::GET, "/api/system/config", Some(&admin), None).await;
    assert_eq!(cfg["data"], next);
    let _ = std::fs::remove_dir_all(dir);
}

async fn raw(app: &Router, method: Method, uri: &str, token: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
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

#[tokio::test]
async fn bucket_storage_and_chunked_uploads() {
    let parts = std::env::temp_dir().join(format!("rusteck-parts-{}", uuid::Uuid::new_v4()));
    let bucket = std::sync::Arc::new(object_store::memory::InMemory::new());
    let settings = || rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::with_store(parts.clone(), bucket.clone(), "s3", None, 1024 * 1024),
        ..Default::default()
    };
    let db = test_db().await;
    let app = rusteck_server::build_app_with(db.clone(), Jwt::new("test-secret", 24), settings()).await.unwrap();
    // A second instance on the same bucket and database.
    let other = rusteck_server::build_app_with(db, Jwt::new("test-secret", 24), settings()).await.unwrap();
    let admin = login(&app, "admin").await;

    // A plain upload lands in the bucket and is served through the server.
    let (status, body) = upload(&app, "/api/files", &admin, "note.txt", b"hello bucket").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let url = body["data"][0]["url"].as_str().unwrap().to_owned();
    assert!(url.starts_with("/uploads/"));
    let (status, got) = raw(&app, Method::GET, &url, &admin, vec![]).await;
    assert_eq!((status, got.as_slice()), (StatusCode::OK, &b"hello bucket"[..]));

    // Chunked: 150 000 bytes in 64 KiB pieces = 3 pieces, sent out of order with a break.
    let data: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
    let start = json!({"name": "big.zip", "size": data.len(), "chunk_size": 65536, "fingerprint": "big.zip-1"});
    let (status, s) = call(&app, Method::POST, "/api/files/chunked", Some(&admin), Some(start.clone())).await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let id = s["data"]["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(s["data"]["chunks"], 3);
    let piece = |i: usize| data[i * 65536..((i + 1) * 65536).min(data.len())].to_vec();
    for i in [2, 0] {
        let (status, _) = raw(&app, Method::PUT, &format!("/api/files/chunked/{id}/{i}"), &admin, piece(i)).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = raw(&app, Method::PUT, &format!("/api/files/chunked/{id}/1"), &admin, vec![1; 10]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a short middle piece is refused");
    let (status, _) = raw(&app, Method::PUT, &format!("/api/files/chunked/{id}/3"), &admin, vec![1; 10]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "out of range");
    let (status, _) = call(&app, Method::POST, &format!("/api/files/chunked/{id}/complete"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "piece 1 is missing");
    // Starting again with the same fingerprint resumes.
    let (_, s) = call(&app, Method::POST, "/api/files/chunked", Some(&admin), Some(start)).await;
    assert_eq!((s["data"]["upload_id"].as_str(), &s["data"]["received"]), (Some(id.as_str()), &json!([0, 2])));
    let (status, _) = raw(&app, Method::GET, &format!("/uploads/_parts/{id}/0"), &admin, vec![]).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "pieces are never served");
    // The last piece goes to the other instance; the first one still finishes the upload.
    let (status, _) = raw(&other, Method::PUT, &format!("/api/files/chunked/{id}/1"), &admin, piece(1)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, done) =
        call(&app, Method::POST, &format!("/api/files/chunked/{id}/complete"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["data"]["size"], 150_000);
    let (_, got) = raw(&app, Method::GET, done["data"]["url"].as_str().unwrap(), &admin, vec![]).await;
    assert!(got == data, "joined file matches");
    let left: Vec<_> = futures::TryStreamExt::try_collect::<Vec<_>>(object_store::ObjectStore::list(
        bucket.as_ref(),
        Some(&object_store::path::Path::from("_parts")),
    ))
    .await
    .unwrap();
    assert!(left.is_empty(), "pieces are cleaned up: {left:?}");

    // Limits and bad ids.
    let big = json!({"name": "huge.zip", "size": 2 * 1024 * 1024, "chunk_size": 65536, "fingerprint": "x"});
    let (status, _) = call(&app, Method::POST, "/api/files/chunked", Some(&admin), Some(big)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = raw(&app, Method::PUT, "/api/files/chunked/..%2Fetc/0", &admin, vec![1]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Deleting removes it from the bucket.
    let ids = json!({"ids": [body["data"][0]["id"].clone()]});
    call(&app, Method::DELETE, "/api/files", Some(&admin), Some(ids)).await;
    let (status, _) = raw(&app, Method::GET, &url, &admin, vec![]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn password_reset_by_mailed_code() {
    let mailer = std::sync::Arc::new(rusteck_server::mail::Mailer::memory("rusteck <noreply@example.com>"));
    let settings = rusteck_server::Settings { mailer: Some(mailer.clone()), ..Default::default() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();
    let (_, options) = call(&app, Method::GET, "/api/auth/options", None, None).await;
    assert_eq!(options["data"]["password_reset"], true);
    let demo = login(&app, "demo").await;
    let profile = json!({"nickname": "Demo User", "email": "Demo@Example.com", "phone": null});
    let (status, body) = call(&app, Method::PUT, "/api/auth/profile", Some(&demo), Some(profile)).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Unknown addresses get the same answer and no mail.
    let (status, _) = call(&app, Method::POST, "/api/auth/forgot", None, Some(json!({"email": "nobody@x.io"}))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) =
        call(&app, Method::POST, "/api/auth/forgot", None, Some(json!({"email": " demo@example.COM "}))).await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let outbox = mailer.outbox();
    assert_eq!(outbox.len(), 1);
    assert_eq!(outbox[0].to, "Demo@Example.com");
    let code: String = outbox[0].body.split("code is ").nth(1).unwrap().chars().take(6).collect();

    // A second request within a minute sends nothing.
    call(&app, Method::POST, "/api/auth/forgot", None, Some(json!({"email": "demo@example.com"}))).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(mailer.outbox().len(), 1);

    let wrong = if code == "000000" { "111111" } else { "000000" };
    let reset = |code: &str| json!({"email": "demo@example.com", "code": code, "password": "brand-new-pass"});
    let (status, _) = call(&app, Method::POST, "/api/auth/reset", None, Some(reset(wrong))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = call(&app, Method::POST, "/api/auth/reset", None, Some(reset(&code))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = call(&app, Method::POST, "/api/auth/reset", None, Some(reset(&code))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a code works once");

    let (status, _) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "old sessions end");
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"username": "demo", "password": "brand-new-pass"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn too_many_wrong_reset_codes_burn_the_code() {
    let mailer = std::sync::Arc::new(rusteck_server::mail::Mailer::memory("noreply@example.com"));
    let settings = rusteck_server::Settings { mailer: Some(mailer.clone()), ..Default::default() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let profile = json!({"nickname": "Administrator", "email": "admin@example.com", "phone": null});
    call(&app, Method::PUT, "/api/auth/profile", Some(&admin), Some(profile)).await;
    call(&app, Method::POST, "/api/auth/forgot", None, Some(json!({"email": "admin@example.com"}))).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let code: String = mailer.outbox()[0].body.split("code is ").nth(1).unwrap().chars().take(6).collect();
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let reset = |code: &str| json!({"email": "admin@example.com", "code": code, "password": "whatever-new"});
    for _ in 0..5 {
        call(&app, Method::POST, "/api/auth/reset", None, Some(reset(wrong))).await;
    }
    let (status, _) = call(&app, Method::POST, "/api/auth/reset", None, Some(reset(&code))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "five misses burn the code");
}

#[tokio::test]
async fn config_bundles_carry_menus_dicts_and_params() {
    let source = app().await;
    let admin = login(&source, "admin").await;
    // Changes on the source: a dictionary with items, a parameter, a new page with a button.
    let (_, id) = call(
        &source,
        Method::POST,
        "/api/dicts",
        Some(&admin),
        Some(json!({"name": "Priority", "code": "priority", "description": null, "enabled": true})),
    )
    .await;
    let dict_id = id["data"].as_i64().unwrap();
    for (label, value) in [("Low", "1"), ("High", "2")] {
        let item = json!({"label": label, "value": value, "color": "blue", "sort": 0, "enabled": true});
        let (status, body) =
            call(&source, Method::POST, &format!("/api/dicts/{dict_id}/items"), Some(&admin), Some(item)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let param = json!({"key": "ui.motto", "name": "Motto", "value": "ship it", "description": null, "public": true});
    call(&source, Method::POST, "/api/params", Some(&admin), Some(param)).await;
    let page = json!({"parent_id": 0, "title": "Reports", "path": "/reports", "component": "reports/index",
        "icon": "Box", "sort": 50, "hidden": false});
    let (_, page_id) = call(&source, Method::POST, "/api/menus", Some(&admin), Some(page)).await;
    let button = json!({"parent_id": page_id["data"], "title": "Run", "path": "", "component": null, "icon": null,
        "sort": 0, "hidden": false, "permission": "reports:run"});
    let (status, body) = call(&source, Method::POST, "/api/menus", Some(&admin), Some(button)).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let export = |app: Router, token: String| async move {
        let req = Request::builder()
            .uri("/api/system/bundle")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        assert!(res.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().contains("rusteck-config-"));
        let mut bundle: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
        bundle.as_object_mut().unwrap().remove("exported_at");
        bundle
    };
    let bundle = export(source.clone(), admin.clone()).await;

    let target = app().await;
    let admin_t = login(&target, "admin").await;
    let (status, dry) =
        call(&target, Method::POST, "/api/system/bundle?dry_run=true", Some(&admin_t), Some(bundle.clone())).await;
    assert_eq!(status, StatusCode::OK, "{dry}");
    assert_eq!(
        (dry["data"]["menus"]["created"].as_u64(), dry["data"]["dicts"]["created"].as_u64()),
        (Some(2), Some(1))
    );
    assert_eq!(dry["data"]["dict_items"]["created"], 2);
    assert_eq!(dry["data"]["params"]["created"], 1);
    assert_ne!(export(target.clone(), admin_t.clone()).await, bundle, "a dry run changes nothing");

    let (_, done) = call(&target, Method::POST, "/api/system/bundle", Some(&admin_t), Some(bundle.clone())).await;
    assert_eq!(done["data"]["menus"]["created"], 2, "{done}");
    assert_eq!(export(target.clone(), admin_t.clone()).await, bundle, "the target now matches the source");
    let (_, again) = call(&target, Method::POST, "/api/system/bundle", Some(&admin_t), Some(bundle.clone())).await;
    for part in ["menus", "dicts", "dict_items", "params"] {
        assert_eq!(
            (again["data"][part]["created"].as_u64(), again["data"][part]["updated"].as_u64()),
            (Some(0), Some(0)),
            "{part}"
        );
    }

    let (status, _) = call(
        &target,
        Method::POST,
        "/api/system/bundle",
        Some(&admin_t),
        Some(json!({"format": "x", "version": 1, "exported_at": ""})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let demo = login(&target, "demo").await;
    let (status, _) = call(&target, Method::POST, "/api/system/bundle", Some(&demo), Some(bundle)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Two instances on one database and one Redis (`TEST_REDIS_URL`): settings saved on one apply on
/// the other, and failed logins count across both.
#[tokio::test]
async fn instances_share_state_through_redis() {
    let Ok(redis_url) = std::env::var("TEST_REDIS_URL") else { return };
    let db = test_db().await;
    let instance = |db: sea_orm::DatabaseConnection| {
        let settings = rusteck_server::Settings { redis_url: Some(redis_url.clone()), ..Default::default() };
        async move { rusteck_server::build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap() }
    };
    let a = instance(db.clone()).await;
    let b = instance(db).await;
    // Subscriptions are set up in the background.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    let admin = login(&a, "admin").await;
    let config = json!({"captcha_after_failures": -1, "max_login_failures": 2, "lockout_minutes": 15,
        "single_login": false, "session_hours": 24, "upload_max_mb": 10});
    let (status, body) = call(&a, Method::PUT, "/api/system/config", Some(&admin), Some(config)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let (_, seen) = call(&b, Method::GET, "/api/system/config", Some(&admin), None).await;
    assert_eq!(seen["data"]["max_login_failures"], 2, "instance B reloaded the settings");

    // A unique user so reruns against the same Redis start from zero failures.
    let name = format!("shared{}", std::process::id());
    let user = json!({"username": name, "password": "secret12", "nickname": "S", "role_ids": [], "enabled": true});
    call(&a, Method::POST, "/api/users", Some(&admin), Some(user)).await;
    let wrong = json!({"username": name, "password": "nope"});
    assert_eq!(call(&a, Method::POST, "/api/auth/login", None, Some(wrong.clone())).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&b, Method::POST, "/api/auth/login", None, Some(wrong)).await.0, StatusCode::BAD_REQUEST);
    let right = json!({"username": name, "password": "secret12"});
    let (status, _) = call(&a, Method::POST, "/api/auth/login", None, Some(right)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "failures on both instances add up to the lockout");
}

#[tokio::test]
async fn api_tokens_act_as_their_user_until_revoked() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    let demo_id = {
        let (_, users) = call(&app, Method::GET, "/api/users?keyword=demo", Some(&admin), None).await;
        users["data"]["list"][0]["id"].as_i64().unwrap()
    };
    let (status, made) = call(
        &app,
        Method::POST,
        "/api/api-tokens",
        Some(&admin),
        Some(json!({"name": "ci", "user_id": demo_id, "expires_days": 30})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let token = made["data"]["token"].as_str().unwrap().to_owned();
    assert!(token.starts_with("rtk_") && token.len() == 44);

    // Acts as demo: its own profile, and demo's permissions (no user admin).
    let (status, who) = call(&app, Method::GET, "/api/auth/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(who["data"]["username"], "demo");
    assert_ne!(who["data"]["id"], me["data"]["id"]);
    assert_eq!(call(&app, Method::GET, "/api/users", Some(&token), None).await.0, StatusCode::FORBIDDEN);
    // Never shown again, and no minting or password changes with a token.
    let (_, list) = call(&app, Method::GET, "/api/api-tokens", Some(&admin), None).await;
    assert_eq!(list["data"]["list"][0]["username"], "demo");
    assert!(!list.to_string().contains(&token));
    let admin_token = {
        let (_, t) = call(
            &app,
            Method::POST,
            "/api/api-tokens",
            Some(&admin),
            Some(json!({"name": "ops", "user_id": me["data"]["id"]})),
        )
        .await;
        t["data"]["token"].as_str().unwrap().to_owned()
    };
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/api-tokens",
        Some(&admin_token),
        Some(json!({"name": "more", "user_id": demo_id})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/auth/password",
        Some(&admin_token),
        Some(json!({"old_password": "123456", "new_password": "hijacked"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, Method::GET, "/api/users", Some(&admin_token), None).await.0, StatusCode::OK);

    // Revoked: refused at once.
    let id = made["data"]["id"].as_i64().unwrap();
    assert_eq!(
        call(&app, Method::DELETE, &format!("/api/api-tokens/{id}"), Some(&admin), None).await.0,
        StatusCode::OK
    );
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(&token), None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some("rtk_madeup"), None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn server_errors_are_recorded_without_leaking_details() {
    use sea_orm::ConnectionTrait;
    let db = test_db().await;
    let app = build_app(db.clone(), Jwt::new("test-secret", 1)).await.unwrap();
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

#[tokio::test]
async fn media_categories_hold_files_and_fold_into_their_parent() {
    let dir = std::env::temp_dir().join(format!("rusteck-cat-{}", uuid::Uuid::new_v4().simple()));
    let settings = rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::new(dir.clone(), 1024),
        ..Default::default()
    };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let mk = |name: &str, parent: Option<i64>| json!({"name": name, "parent_id": parent});
    let (_, top) = call(&app, Method::POST, "/api/file-categories", Some(&admin), Some(mk("Marketing", None))).await;
    let top = top["data"].as_i64().unwrap();
    let (_, sub) = call(&app, Method::POST, "/api/file-categories", Some(&admin), Some(mk("Banners", Some(top)))).await;
    let sub = sub["data"].as_i64().unwrap();
    // No cycles.
    let (status, _) =
        call(&app, Method::PUT, &format!("/api/file-categories/{top}"), Some(&admin), Some(mk("Marketing", Some(sub))))
            .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = upload(&app, &format!("/api/files?category_id={sub}"), &admin, "a.png", b"\x89PNG one").await;
    assert_eq!(status, StatusCode::OK);
    let (_, loose) = upload(&app, "/api/files", &admin, "b.png", b"\x89PNG two").await;
    let loose_id = loose["data"][0]["id"].as_i64().unwrap();
    assert_eq!(
        upload(&app, "/api/files?category_id=9999", &admin, "c.png", b"\x89PNG").await.0,
        StatusCode::BAD_REQUEST
    );

    let count = |q: String| {
        let app = app.clone();
        let admin = admin.clone();
        async move {
            call(&app, Method::GET, &format!("/api/files?{q}"), Some(&admin), None).await.1["data"]["total"].clone()
        }
    };
    assert_eq!(count(format!("category={top}")).await, 1, "a category lists its subcategories' files");
    assert_eq!(count("category=none".into()).await, 1);

    let (_, moved) = call(
        &app,
        Method::PUT,
        "/api/files/category",
        Some(&admin),
        Some(json!({"ids": [loose_id], "category_id": top})),
    )
    .await;
    assert_eq!(moved["data"], 1);
    let (_, cats) = call(&app, Method::GET, "/api/file-categories", Some(&admin), None).await;
    assert_eq!(cats["data"]["uncategorised"], 0);

    // Deleting Marketing moves its file and Banners to the top level.
    assert_eq!(
        call(&app, Method::DELETE, &format!("/api/file-categories/{top}"), Some(&admin), None).await.0,
        StatusCode::OK
    );
    let (_, cats) = call(&app, Method::GET, "/api/file-categories", Some(&admin), None).await;
    assert_eq!(cats["data"]["list"].as_array().unwrap().len(), 1);
    assert_eq!(cats["data"]["list"][0]["parent_id"], Value::Null);
    assert_eq!(cats["data"]["uncategorised"], 1);
    assert_eq!(count(format!("category={sub}")).await, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn export_templates_round_trip_a_table_and_keep_secrets_out() {
    use rusteck_server::excel;
    let app = app().await;
    let admin = login(&app, "admin").await;
    let template = |table: &str, columns: Value| {
        json!({"key": "params", "name": "Parameters", "table_name": table, "columns": columns,
            "conditions": [{"column": "key", "op": "like", "param": "kw"}], "order_by": "key", "import_enabled": true})
    };
    let cols = json!([{"column": "key", "header": "Key"}, {"column": "name", "header": "Name"},
        {"column": "value", "header": "Value"}, {"column": "public", "header": "Public"}]);
    // Secrets and internal tables are off limits; unknown columns are refused.
    for (table, columns) in [
        ("sys_users", json!([{"column": "password", "header": "P"}])),
        ("sys_api_tokens", json!([{"column": "name", "header": "N"}])),
        ("sys_params", json!([{"column": "nope", "header": "N"}])),
        ("sys_params; DROP TABLE sys_users", json!([{"column": "key", "header": "K"}])),
    ] {
        let (status, body) =
            call(&app, Method::POST, "/api/export-templates", Some(&admin), Some(template(table, columns))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{table}: {body}");
    }
    let (_, cols_of_users) =
        call(&app, Method::GET, "/api/export-templates/tables/sys_users", Some(&admin), None).await;
    assert!(!cols_of_users.to_string().contains("password"));

    let (status, body) =
        call(&app, Method::POST, "/api/export-templates", Some(&admin), Some(template("sys_params", cols))).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Import two rows (one boolean in words), all or nothing.
    let sheet = excel::workbook(
        "P",
        &["Key", "Name", "Value", "Public"],
        vec![
            vec!["shop.currency".into(), "Currency".into(), "CNY".into(), "是".into()],
            vec!["shop.tax".into(), "Tax".into(), 13_i64.into(), "false".into()],
        ],
    )
    .unwrap();
    let (status, res) = upload(&app, "/api/export-templates/params/import", &admin, "p.xlsx", &sheet).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["imported"], 2);
    let bad = excel::workbook(
        "P",
        &["Key", "Name", "Value", "Public"],
        vec![
            vec!["shop.a".into(), "A".into(), "1".into(), "true".into()],
            vec!["shop.b".into(), "B".into(), "2".into(), "maybe".into()],
        ],
    )
    .unwrap();
    let (status, res) = upload(&app, "/api/export-templates/params/import", &admin, "p.xlsx", &bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["msg"].as_str().unwrap().starts_with("row 3"), "{res}");

    // Export with the condition fed from the query string.
    let (status, bytes) = download(&app, "/api/export-templates/params/export?kw=shop.", &admin).await;
    assert_eq!(status, StatusCode::OK);
    let rows = excel::read_rows(&bytes).unwrap();
    assert_eq!(rows.len(), 2, "shop.a was rolled back");
    assert_eq!((rows[0]["key"].as_str(), rows[0]["public"].as_str()), ("shop.currency", "true"));
    assert_eq!(rows[1]["value"], "13");
    let (_, sample) = download(&app, "/api/export-templates/params/sample", &admin).await;
    assert!(excel::read_rows(&sample).is_err() || excel::read_rows(&sample).unwrap().is_empty());
}

#[tokio::test]
async fn codegen_templates_can_be_overridden_per_checkout() {
    let root = std::env::temp_dir().join(format!("rusteck-tpl-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&root).unwrap();
    let settings = rusteck_server::Settings { codegen_root: Some(root.clone()), ..Default::default() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, list) = call(&app, Method::GET, "/api/codegen/templates", Some(&admin), None).await;
    let entity = list["data"].as_array().unwrap().iter().find(|t| t["name"] == "entity.rs.tpl").unwrap().clone();
    assert_eq!(entity["custom"], Value::Null);
    assert_eq!(list["data"].as_array().unwrap().len(), 3);

    // A house header, and the derive line without the `__EQ__` slot.
    let custom = format!("// Generated in house style.\n{}", entity["builtin"].as_str().unwrap().replace("__EQ__", ""));
    let (status, saved) =
        call(&app, Method::PUT, "/api/codegen/templates/entity.rs.tpl", Some(&admin), Some(json!({"content": custom})))
            .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["missing"], json!(["__EQ__"]));
    assert!(root.join("server/codegen-templates/entity.rs.tpl").exists());

    let spec =
        json!({"name": "book", "title": "图书", "fields": [{"name": "title", "title": "书名", "kind": "string"}]});
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec.clone())).await;
    let entity_file =
        files["data"].as_array().unwrap().iter().find(|f| f["path"].as_str().unwrap().ends_with("entity.rs")).unwrap();
    assert!(entity_file["content"].as_str().unwrap().starts_with("// Generated in house style."));

    let unknown =
        call(&app, Method::PUT, "/api/codegen/templates/evil.sh", Some(&admin), Some(json!({"content": "x"}))).await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    let (_, reset) = call(&app, Method::DELETE, "/api/codegen/templates/entity.rs.tpl", Some(&admin), None).await;
    assert_eq!(reset["data"]["custom"], Value::Null);
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec.clone())).await;
    assert!(!files.to_string().contains("house style"));

    // Extra templates add files, only inside the feature's own folders.
    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/codegen/extra-templates/escape",
        Some(&admin),
        Some(json!({"target": "server/src/lib.rs", "content": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, extras) = call(
        &app,
        Method::PUT,
        "/api/codegen/extra-templates/api-client",
        Some(&admin),
        Some(json!({"target": "web/src/pages/plugins/__NAME__/api.ts", "content": "export const API = '/plugins/__NAME__/items'\n"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{extras}");
    assert_eq!(extras["data"]["list"][0]["id"], "api-client");
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec.clone())).await;
    let api =
        files["data"].as_array().unwrap().iter().find(|f| f["path"] == "web/src/pages/plugins/book/api.ts").unwrap();
    assert_eq!(api["content"], "export const API = '/plugins/book/items'\n");
    let (_, extras) = call(&app, Method::DELETE, "/api/codegen/extra-templates/api-client", Some(&admin), None).await;
    assert_eq!(extras["data"]["list"], json!([]));
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec)).await;
    assert_eq!(files["data"].as_array().unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn upgrades_grant_new_file_apis_to_roles_that_manage_files() {
    use sea_orm::ConnectionTrait;
    let db = test_db().await;
    let app = build_app(db.clone(), Jwt::new("test-secret", 1)).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let user_role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let id = |method: &str, path: &str| {
        apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == path && a["method"] == method).unwrap()
            ["id"]
            .clone()
    };
    let set = |ids: Value| {
        let app = app.clone();
        let admin = admin.clone();
        let user_role = user_role.clone();
        async move {
            let (status, _) = call(
                &app,
                Method::PUT,
                &format!("/api/roles/{user_role}/apis"),
                Some(&admin),
                Some(json!({ "ids": ids })),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }
    };
    // A role from before media categories: it can list and rename files, nothing more.
    set(json!([id("GET", "/api/files"), id("PUT", "/api/files/{id}")])).await;
    db.execute_unprepared("DELETE FROM sys_seed_history WHERE name = 'grant:file_categories'").await.unwrap();

    let upgraded = build_app(db.clone(), Jwt::new("test-secret", 1)).await.unwrap();
    let demo = login(&upgraded, "demo").await;
    let (status, _) = call(&upgraded, Method::GET, "/api/file-categories", Some(&demo), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) =
        call(&upgraded, Method::POST, "/api/file-categories", Some(&demo), Some(json!({"name": "Banners"}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, granted) = call(&upgraded, Method::GET, &format!("/api/roles/{user_role}/apis"), Some(&admin), None).await;
    assert_eq!(granted["data"].as_array().unwrap().len(), 7, "{granted}");
    let (status, _) = call(&upgraded, Method::DELETE, "/api/files", Some(&demo), Some(json!({"ids": []}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "deleting files was never granted");

    // Runs once: a revocation survives the next restart.
    set(json!([id("GET", "/api/files")])).await;
    let again = build_app(db, Jwt::new("test-secret", 1)).await.unwrap();
    let (status, _) = call(&again, Method::GET, "/api/file-categories", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn export_templates_can_be_limited_to_roles() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let role = |code: &str| roles["data"].as_array().unwrap().iter().find(|r| r["code"] == code).unwrap()["id"].clone();
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let api = |method: &str, path: &str| {
        apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == path && a["method"] == method).unwrap()
            ["id"]
            .clone()
    };
    for (key, roles) in
        [("open", json!([])), ("users-only", json!([role("user")])), ("admins-only", json!([role("admin")]))]
    {
        let body = json!({"key": key, "name": key, "table_name": "sys_params", "role_ids": roles,
            "columns": [{"column": "key", "header": "Key"}]});
        let (status, res) = call(&app, Method::POST, "/api/export-templates", Some(&admin), Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{res}");
    }
    let keys = |v: &Value| {
        v["data"].as_array().unwrap().iter().map(|t| t["key"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };

    // Without the export API nothing is offered.
    let (_, none) =
        call(&app, Method::GET, "/api/export-templates/available?table=sys_params", Some(&demo), None).await;
    assert_eq!(keys(&none), Vec::<String>::new());
    let grant = json!({"ids": [api("GET", "/api/export-templates/{key}/export")]});
    call(&app, Method::PUT, &format!("/api/roles/{}/apis", role("user")), Some(&admin), Some(grant)).await;

    let (_, offered) =
        call(&app, Method::GET, "/api/export-templates/available?table=sys_params", Some(&demo), None).await;
    assert_eq!(keys(&offered), ["open", "users-only"]);
    assert_eq!(offered["data"][0]["can_import"], false);
    let (status, _) = raw(&app, Method::GET, "/api/export-templates/users-only/export", &demo, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = raw(&app, Method::GET, "/api/export-templates/admins-only/export", &demo, vec![]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, all) = call(&app, Method::GET, "/api/export-templates/available", Some(&admin), None).await;
    assert_eq!(keys(&all).len(), 3);
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/export-templates",
        Some(&admin),
        Some(json!({"key": "available", "name": "x", "table_name": "sys_params", "columns": [{"column": "key", "header": "K"}]})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "reserved key");
}

#[tokio::test]
async fn api_tokens_can_be_scoped_and_rate_limited() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    let admin_id = me["data"]["id"].clone();
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let list_users = apis["data"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["path"] == "/api/users" && a["method"] == "GET")
        .unwrap()["id"]
        .clone();
    let make = |body: Value| {
        let (app, admin) = (app.clone(), admin.clone());
        async move {
            let (status, made) = call(&app, Method::POST, "/api/api-tokens", Some(&admin), Some(body)).await;
            (status, made["data"]["token"].as_str().map(str::to_owned))
        }
    };
    let (status, _) = make(json!({"name": "bad", "user_id": admin_id, "scopes": [999_999]})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Scoped: even an admin's token reaches only its APIs.
    let (status, scoped) = make(json!({"name": "reader", "user_id": admin_id, "scopes": [list_users]})).await;
    assert_eq!(status, StatusCode::OK);
    let scoped = scoped.unwrap();
    assert_eq!(call(&app, Method::GET, "/api/users", Some(&scoped), None).await.0, StatusCode::OK);
    assert_eq!(call(&app, Method::GET, "/api/roles", Some(&scoped), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(&scoped), None).await.0, StatusCode::FORBIDDEN);
    let (_, listed) = call(&app, Method::GET, "/api/api-tokens", Some(&admin), None).await;
    let reader = listed["data"]["list"].as_array().unwrap().iter().find(|t| t["name"] == "reader").unwrap();
    assert_eq!(reader["scopes"], json!([list_users]));

    // Two requests a minute: the third is refused.
    let (_, limited) = make(json!({"name": "slow", "user_id": admin_id, "rate_limit": 2})).await;
    let limited = limited.unwrap();
    for _ in 0..2 {
        assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(&limited), None).await.0, StatusCode::OK);
    }
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(&limited), None).await.0, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn plugins_travel_as_packages_between_checkouts() {
    let make_checkout = || {
        let root = std::env::temp_dir().join(format!("rusteck-pkg-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(root.join("server/src/plugins")).unwrap();
        std::fs::write(
            root.join("server/src/plugins/mod.rs"),
            "// codegen:mods\nfn installed() {\n    vec![\n        // codegen:installed\n    ]\n}\n",
        )
        .unwrap();
        root
    };
    let (from, to) = (make_checkout(), make_checkout());
    std::fs::create_dir_all(from.join("server/src/plugins/shop")).unwrap();
    std::fs::write(from.join("server/src/plugins/shop/mod.rs"), "pub struct ShopPlugin;\n").unwrap();
    std::fs::create_dir_all(from.join("web/src/pages/plugins/shop")).unwrap();
    std::fs::write(from.join("web/src/pages/plugins/shop/index.tsx"), "export default 1\n").unwrap();

    let app_on = |root: std::path::PathBuf| async move {
        let settings = rusteck_server::Settings { codegen_root: Some(root), ..Default::default() };
        rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap()
    };
    let source = app_on(from.clone()).await;
    let admin = login(&source, "admin").await;
    let (status, zip) = raw(&source, Method::GET, "/api/plugins/shop/package", &admin, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(zip.starts_with(b"PK"));

    let target = app_on(to.clone()).await;
    let admin = login(&target, "admin").await;
    let (status, body) = upload(&target, "/api/plugins/import", &admin, "shop.zip", &zip).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["name"], "shop");
    assert_eq!(std::fs::read_to_string(to.join("web/src/pages/plugins/shop/index.tsx")).unwrap(), "export default 1\n");
    let registry = std::fs::read_to_string(to.join("server/src/plugins/mod.rs")).unwrap();
    assert!(registry.contains("pub mod shop;") && registry.contains("Arc::new(shop::ShopPlugin),"), "{registry}");
    // Never twice; and it can be removed like a generated plugin.
    let (status, _) = upload(&target, "/api/plugins/import", &admin, "shop.zip", &zip).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, info) = call(&target, Method::GET, "/api/codegen", Some(&admin), None).await;
    assert!(info["data"]["generated"].as_array().unwrap().contains(&json!("shop")), "{info}");
    for root in [from, to] {
        let _ = std::fs::remove_dir_all(root);
    }
}

#[tokio::test]
async fn database_can_be_chosen_in_the_browser() {
    let dir = std::env::temp_dir().join(format!("rusteck-dbsetup-{}", uuid::Uuid::new_v4().simple()));
    let file = dir.join("database.url");
    let (tx, rx) = tokio::sync::oneshot::channel();
    let app = rusteck_server::dbsetup::router(Some("tok".into()), file.clone(), tx);
    let (_, status) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(status["data"]["database_required"], true);

    let sqlite = format!("sqlite://{}?mode=rwc", dir.join("app.db").display());
    std::fs::create_dir_all(&dir).unwrap();
    let body = |token: &str, url: &str| json!({"url": url, "token": token});
    let (status, _) = call(&app, Method::POST, "/api/setup/database/test", None, Some(body("nope", &sqlite))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&app, Method::POST, "/api/setup/database/test", None, Some(body("tok", "ftp://x"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, tested) = call(&app, Method::POST, "/api/setup/database/test", None, Some(body("tok", &sqlite))).await;
    assert_eq!((status, tested["data"]["backend"].as_str()), (StatusCode::OK, Some("sqlite")), "{tested}");
    assert!(!file.exists(), "testing saves nothing");

    let (status, _) = call(&app, Method::POST, "/api/setup/database", None, Some(body("tok", &sqlite))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rx.await.unwrap(), sqlite);
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), sqlite);
    let (status, _) = call(&app, Method::POST, "/api/setup/database", None, Some(body("tok", &sqlite))).await;
    assert_eq!(status, StatusCode::CONFLICT, "only once");
    let _ = std::fs::remove_dir_all(dir);
}

/// A plugin that keeps its table in the `reports` database.
struct ReportsPlugin;

#[sea_orm_migration::async_trait::async_trait]
impl rusteck_server::plugins::Plugin for ReportsPlugin {
    fn name(&self) -> &'static str {
        "reports"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn description(&self) -> &'static str {
        "test"
    }
    fn database(&self) -> Option<&'static str> {
        Some("reports")
    }
    async fn migrate(&self, db: &sea_orm::DatabaseConnection) -> anyhow::Result<()> {
        use sea_orm::ConnectionTrait;
        db.execute_unprepared("CREATE TABLE IF NOT EXISTS report_rows (id INTEGER PRIMARY KEY)").await?;
        Ok(())
    }
}

#[tokio::test]
async fn plugins_and_generated_code_can_use_another_database() {
    use sea_orm::ConnectionTrait;
    let plugins =
        || -> Vec<std::sync::Arc<dyn rusteck_server::plugins::Plugin>> { vec![std::sync::Arc::new(ReportsPlugin)] };
    // Without the database it names, the server refuses to start.
    let settings = rusteck_server::Settings { plugins: plugins(), ..Default::default() };
    let err = rusteck_server::build_app_with(test_db().await, Jwt::new("t", 1), settings).await.err().unwrap();
    assert!(err.to_string().contains("DATABASE_URL_REPORTS"), "{err}");

    let reports = Database::connect("sqlite::memory:").await.unwrap();
    let main = test_db().await;
    let settings = rusteck_server::Settings {
        plugins: plugins(),
        databases: [("reports".to_owned(), reports.clone())].into(),
        ..Default::default()
    };
    let app = rusteck_server::build_app_with(main.clone(), Jwt::new("t", 1), settings).await.unwrap();
    assert!(reports.execute_unprepared("SELECT * FROM report_rows").await.is_ok(), "table in the reports database");
    assert!(main.execute_unprepared("SELECT * FROM report_rows").await.is_err(), "not in the main one");

    let admin = login(&app, "admin").await;
    let (_, info) = call(&app, Method::GET, "/api/codegen", Some(&admin), None).await;
    assert_eq!(info["data"]["databases"], json!(["reports"]));
    let (_, tables) = call(&app, Method::GET, "/api/codegen/tables?database=reports", Some(&admin), None).await;
    assert_eq!(tables["data"], json!(["report_rows"]));
    let spec = |db: &str| json!({"name": "sale", "title": "Sales", "database": db, "fields": [{"name": "amount", "title": "Amount", "kind": "int"}]});
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec("nowhere"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec("reports"))).await;
    assert_eq!(status, StatusCode::OK, "{files}");
    let module =
        files["data"].as_array().unwrap().iter().find(|f| f["path"].as_str().unwrap().ends_with("mod.rs")).unwrap();
    let module = module["content"].as_str().unwrap();
    assert!(module.contains("state.db_for(\"reports\")") && module.contains("Some(\"reports\")"), "{module}");
    assert!(!module.contains("&state.db)"), "{module}");
}

#[tokio::test]
async fn forms_are_designed_filled_and_exported() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let schema = json!({"fields": [
        {"kind": "text", "name": "name", "label": "Name", "required": true},
        {"kind": "select", "name": "gender", "label": "Gender", "dict": "gender"},
        {"kind": "checkbox", "name": "days", "label": "Days", "options": [{"label": "Mon", "value": "mon"}, {"label": "Tue", "value": "tue"}]},
    ]});
    let body = json!({"key": "signup", "name": "Sign-up", "schema": schema});
    let (status, id) = call(&app, Method::POST, "/api/forms", Some(&admin), Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{id}");
    let id = id["data"].as_i64().unwrap();
    let (status, _) = call(&app, Method::POST, "/api/forms", Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Managing forms needs the permission; filling one only a session.
    assert_eq!(call(&app, Method::GET, "/api/forms", Some(&demo), None).await.0, StatusCode::FORBIDDEN);
    let (_, open) = call(&app, Method::GET, "/api/forms/fill/signup", Some(&demo), None).await;
    assert_eq!(open["data"]["dicts"]["gender"][0]["value"], "1", "{open}");
    let (status, _) =
        call(&app, Method::POST, "/api/forms/fill/signup", Some(&demo), Some(json!({"gender": "9"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let answer = json!({"name": "Ann", "gender": "2", "days": ["tue", "mon"]});
    let (status, _) = call(&app, Method::POST, "/api/forms/fill/signup", Some(&demo), Some(answer)).await;
    assert_eq!(status, StatusCode::OK);

    let (_, subs) = call(&app, Method::GET, &format!("/api/forms/{id}/submissions"), Some(&admin), None).await;
    assert_eq!(subs["data"]["total"], 1);
    assert_eq!(subs["data"]["list"][0]["username"], "demo");
    assert_eq!(subs["data"]["list"][0]["data"]["days"], json!(["tue", "mon"]));
    let (status, xlsx) = raw(&app, Method::GET, &format!("/api/forms/{id}/submissions/export"), &admin, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let rows = rusteck_server::excel::read_rows(&xlsx).unwrap();
    assert_eq!(rows[0].get("gender").map(String::as_str), Some("Female"), "{rows:?}");
    assert_eq!(rows[0].get("days").map(String::as_str), Some("Tue, Mon"));
    let (_, forms) = call(&app, Method::GET, "/api/forms", Some(&admin), None).await;
    assert_eq!(forms["data"]["list"][0]["submissions"], 1);

    // A closed form can't be opened; deleting it drops its answers.
    let closed = json!({"key": "signup", "name": "Sign-up", "schema": schema, "enabled": false});
    call(&app, Method::PUT, &format!("/api/forms/{id}"), Some(&admin), Some(closed)).await;
    assert_eq!(call(&app, Method::GET, "/api/forms/fill/signup", Some(&demo), None).await.0, StatusCode::NOT_FOUND);
    call(&app, Method::DELETE, "/api/forms", Some(&admin), Some(json!({"ids": [id]}))).await;
    let (status, _) = call(&app, Method::GET, &format!("/api/forms/{id}/submissions"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A stand-in for the Anthropic API: checks the request and answers with `answers` in turn.
async fn fake_claude(answers: Vec<Value>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<(HeaderMapLite, Value)>>>) {
    use axum::routing::post;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    let answers = std::sync::Arc::new(std::sync::Mutex::new(answers.into_iter()));
    let fake = Router::new().route(
        "/v1/messages",
        post(move |headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>| {
            let log = log.clone();
            let answers = answers.clone();
            async move {
                let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
                log.lock().unwrap().push(((h("x-api-key"), h("anthropic-version"), h("anthropic-beta")), body));
                let text = answers.lock().unwrap().next().unwrap().to_string();
                axum::Json(json!({"content": [{"type": "text", "text": text}], "stop_reason": "end_turn"}))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    (format!("http://{addr}"), seen)
}

type HeaderMapLite = (String, String, String);

#[tokio::test]
async fn ai_drafts_forms_and_specs_through_claude() {
    let bad_form = json!({"name": "x", "key": "x", "description": "", "fields": []});
    let form = json!({"name": "Leave request", "key": "leave", "description": "Ask for days off", "fields": [
        {"kind": "date", "name": "start", "label": "From", "required": true, "width": "half"},
        {"kind": "date", "name": "end", "label": "To", "required": true, "width": "half"},
        {"kind": "select", "name": "gender", "label": "Gender", "required": false, "dict": "gender"},
    ]});
    let spec = json!({"name": "books", "title": "Books", "description": "", "icon": "Book", "fields": [
        {"name": "title", "title": "Title", "kind": "string", "required": true, "searchable": true, "in_list": true, "filter": false, "dict": ""},
    ]});
    let (url, seen) = fake_claude(vec![bad_form, form, spec]).await;
    let ai = rusteck_server::ai::Ai::new(rusteck_server::ai::Provider::Anthropic, &url, "test-key", None).unwrap();
    let settings = rusteck_server::Settings { ai: Some(std::sync::Arc::new(ai)), ..Default::default() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;

    let (_, status) = call(&app, Method::GET, "/api/ai/status", Some(&admin), None).await;
    assert_eq!(status["data"]["model"], "claude-opus-5-5");
    // The first answer has no fields: it's sent back with the error and asked again.
    let (code, res) =
        call(&app, Method::POST, "/api/ai/forms", Some(&admin), Some(json!({"prompt": "leave request"}))).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["schema"]["fields"][2]["dict"], "gender");
    let (code, res) =
        call(&app, Method::POST, "/api/ai/codegen", Some(&admin), Some(json!({"prompt": "a book list"}))).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["fields"][0]["dict"], Value::Null);

    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 3);
    let ((key, version, beta), body) = &seen[0];
    assert_eq!(
        (key.as_str(), version.as_str(), beta.as_str()),
        ("test-key", "2026-10-21", "server-side-fallback-2026-07-01")
    );
    assert_eq!(body["model"], "claude-opus-5-5");
    assert_eq!(body["fallbacks"], "default");
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    assert!(body["system"].as_str().unwrap().contains("gender"), "dictionaries are offered");
    assert!(seen[1].1["messages"][0]["content"].as_str().unwrap().contains("rejected"));

    // Without a key the endpoints say how to turn it on.
    let plain = build_app(test_db().await, Jwt::new("test-secret", 1)).await.unwrap();
    let admin = login(&plain, "admin").await;
    let (code, res) = call(&plain, Method::POST, "/api/ai/forms", Some(&admin), Some(json!({"prompt": "x"}))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(res["msg"].as_str().unwrap().contains("ANTHROPIC_API_KEY"));
}

#[tokio::test]
async fn mcp_clients_use_the_api_with_the_callers_permissions() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let rpc =
        |id: i64, method: &str, params: Value| json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    let (code, init) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(rpc(1, "initialize", json!({"protocolVersion": "2025-06-18"}))),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "rusteck");
    let (code, _) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})),
    )
    .await;
    assert_eq!(code, StatusCode::ACCEPTED);
    let (_, list) = call(&app, Method::POST, "/api/mcp", Some(&admin), Some(rpc(2, "tools/list", json!({})))).await;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 2);

    let tool = |id, name: &str, args: Value| rpc(id, "tools/call", json!({"name": name, "arguments": args}));
    let (_, eps) =
        call(&app, Method::POST, "/api/mcp", Some(&admin), Some(tool(3, "list_endpoints", json!({"keyword": "dict"}))))
            .await;
    let text = eps["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("GET /api/dicts"), "{text}");
    assert!(!text.contains("/api/users"));
    let (_, users) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(tool(4, "call_endpoint", json!({"method": "GET", "path": "/api/users", "query": {"keyword": "demo"}}))),
    )
    .await;
    let text = users["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("HTTP 200") && text.contains("\"demo\""), "{text}");
    let (_, nested) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(tool(5, "call_endpoint", json!({"method": "POST", "path": "/api/mcp", "body": {}}))),
    )
    .await;
    assert_eq!(nested["result"]["isError"], true);

    // The endpoint is a permission like any other: demo doesn't have it.
    let demo = login(&app, "demo").await;
    let (code, _) = call(&app, Method::POST, "/api/mcp", Some(&demo), Some(rpc(1, "ping", json!({})))).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn tenants_are_kept_apart() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = json!({"code": "acme", "name": "Acme", "admin_username": "acme_admin", "admin_password": "123456", "max_users": 2});
    let (code, res) = call(&app, Method::POST, "/api/tenants", Some(&admin), Some(body)).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    let tenant = res["data"].as_i64().unwrap();
    let acme = login(&app, "acme_admin").await;

    // Its admin sees only its own tenant…
    let (_, users) = call(&app, Method::GET, "/api/users", Some(&acme), None).await;
    assert_eq!(users["data"]["total"], 1, "{users}");
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&acme), None).await;
    let roles = roles["data"].as_array().unwrap().clone();
    assert_eq!(roles.len(), 1);
    let acme_role = roles[0]["id"].as_i64().unwrap();
    // …and can't run the installation, whatever its role holds.
    assert_eq!(call(&app, Method::GET, "/api/tenants", Some(&acme), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, Method::GET, "/api/codegen/info", Some(&acme), None).await.0, StatusCode::FORBIDDEN);
    let (code, _) = call(&app, Method::GET, "/api/dicts", Some(&acme), None).await;
    assert_ne!(code, StatusCode::FORBIDDEN, "dictionaries stay readable");

    // Users go into the tenant, with the tenant's roles only.
    let (_, platform_roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let demo_role = platform_roles["data"].as_array().unwrap().iter().find(|r| r["code"] != "admin").unwrap()["id"]
        .as_i64()
        .unwrap();
    let bob = json!({"username": "acme_bob", "password": "123456", "nickname": "Bob", "role_ids": [demo_role]});
    assert_eq!(call(&app, Method::POST, "/api/users", Some(&acme), Some(bob)).await.0, StatusCode::BAD_REQUEST);
    let bob = json!({"username": "acme_bob", "password": "123456", "nickname": "Bob", "role_ids": [acme_role]});
    let (code, res) = call(&app, Method::POST, "/api/users", Some(&acme), Some(bob)).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    let carol = json!({"username": "acme_carol", "password": "123456", "nickname": "Carol"});
    assert_eq!(
        call(&app, Method::POST, "/api/users", Some(&acme), Some(carol)).await.0,
        StatusCode::BAD_REQUEST,
        "max 2 users"
    );
    let (_, all) = call(&app, Method::GET, "/api/users?page_size=100", Some(&admin), None).await;
    let admin_id = all["data"]["list"].as_array().unwrap().iter().find(|u| u["username"] == "admin").unwrap()["id"]
        .as_i64()
        .unwrap();
    let edit = json!({"nickname": "x", "enabled": true, "role_ids": []});
    assert_eq!(
        call(&app, Method::PUT, &format!("/api/users/{admin_id}"), Some(&acme), Some(edit)).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, Method::PUT, &format!("/api/roles/{demo_role}/menus"), Some(&acme), Some(json!({"ids": []})))
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // Roles can be given only what the tenant admin holds.
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=1000", Some(&admin), None).await;
    let tenants_api =
        apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == "/api/tenants").unwrap()["id"]
            .as_i64()
            .unwrap();
    let (code, res) =
        call(&app, Method::POST, "/api/roles", Some(&acme), Some(json!({"name": "Staff", "code": "acme_staff"}))).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    let staff = res["data"].as_i64().unwrap();
    let (code, _) =
        call(&app, Method::PUT, &format!("/api/roles/{staff}/apis"), Some(&acme), Some(json!({"ids": [tenants_api]})))
            .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // Forms: a tenant's form is for its own people.
    let form = json!({"key": "acme-survey", "name": "Survey", "schema": {"fields": [{"kind": "text", "name": "a", "label": "A"}]}});
    assert_eq!(call(&app, Method::POST, "/api/forms", Some(&acme), Some(form)).await.0, StatusCode::OK);
    let bob = login(&app, "acme_bob").await;
    assert_eq!(call(&app, Method::GET, "/api/forms/fill/acme-survey", Some(&bob), None).await.0, StatusCode::OK);
    let demo = login(&app, "demo").await;
    assert_eq!(
        call(&app, Method::GET, "/api/forms/fill/acme-survey", Some(&demo), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, forms) = call(&app, Method::GET, "/api/forms", Some(&admin), None).await;
    assert_eq!(forms["data"]["total"], 1, "the platform sees every tenant's forms");

    // Disabling the tenant shuts its users out at once; a tenant with users can't be deleted.
    let off = json!({"name": "Acme", "enabled": false});
    assert_eq!(
        call(&app, Method::PUT, &format!("/api/tenants/{tenant}"), Some(&admin), Some(off)).await.0,
        StatusCode::OK
    );
    assert_eq!(call(&app, Method::GET, "/api/users", Some(&acme), None).await.0, StatusCode::FORBIDDEN);
    let (code, _) =
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "acme_bob", "password": "123456"})))
            .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    assert_eq!(
        call(&app, Method::DELETE, &format!("/api/tenants/{tenant}"), Some(&admin), None).await.0,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn system_pages_are_grouped_in_the_menu() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, tree) = call(&app, Method::GET, "/api/auth/menus", Some(&admin), None).await;
    let top: Vec<String> =
        tree["data"].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap().to_owned()).collect();
    for group in ["/access", "/org", "/system", "/ops", "/dev"] {
        assert!(top.contains(&group.to_owned()), "{group} in {top:?}");
    }
    let org = tree["data"].as_array().unwrap().iter().find(|m| m["path"] == "/org").unwrap();
    assert!(org["children"].as_array().unwrap().iter().any(|m| m["path"] == "/system/users"));
    // A role keeps the pages it had, now inside their groups.
    let demo = login(&app, "demo").await;
    let (_, tree) = call(&app, Method::GET, "/api/auth/menus", Some(&demo), None).await;
    let top: Vec<&str> = tree["data"].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap()).collect();
    assert!(!top.contains(&"/dev"), "{top:?}");
}
