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
        storage: rusteck_server::storage::Storage { dir: dir.clone(), max_bytes: 1024 },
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
    let system = menus["data"].as_array().unwrap().iter().find(|m| m["path"] == "/system").unwrap();
    assert!(
        system["children"].as_array().unwrap().iter().any(|m| m["path"] == "/system/api-docs" && m["embed"] == true)
    );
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
