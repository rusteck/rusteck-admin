//! `DEMO_MODE`: the published accounts can't be locked, deleted or re-passworded, and writes that
//! would lock visitors out, store files or reach outside the server are refused.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use rusteck_server::{Settings, auth::Jwt, build_app_with, state::DemoAccount};
use serde_json::{Value, json};

use crate::common::{call, login, test_db, test_settings, upload};

fn account(username: &str) -> DemoAccount {
    DemoAccount { username: username.into(), password: "123456".into() }
}

async fn demo_app() -> Router {
    let settings = Settings { demo: true, demo_accounts: vec![account("admin"), account("demo")], ..test_settings() };
    build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap()
}

async fn user_id(app: &Router, admin: &str, username: &str) -> i64 {
    let (_, users) = call(app, Method::GET, &format!("/api/users?keyword={username}"), Some(admin), None).await;
    let list = users["data"]["list"].as_array().unwrap();
    list.iter().find(|u| u["username"] == username).unwrap()["id"].as_i64().unwrap()
}

fn refused(status: StatusCode, body: &Value, what: &str) {
    assert_eq!(status, StatusCode::FORBIDDEN, "{what}: {body}");
    assert!(body["msg"].as_str().unwrap_or_default().contains("demo"), "{what}: {body}");
}

#[test]
fn parses_demo_accounts() {
    assert_eq!(
        DemoAccount::parse_list(" admin:p:w ,demo:123456,broken,:nouser,"),
        vec![
            DemoAccount { username: "admin".into(), password: "p:w".into() },
            DemoAccount { username: "demo".into(), password: "123456".into() },
        ]
    );
}

#[tokio::test]
async fn login_page_lists_accounts_only_on_a_demo() {
    let app = demo_app().await;
    let (_, options) = call(&app, Method::GET, "/api/auth/options", None, None).await;
    assert_eq!(options["data"]["demo"], true);
    assert_eq!(options["data"]["demo_accounts"][1], json!({"username": "demo", "password": "123456"}));

    let settings = Settings { demo_accounts: vec![account("admin")], ..test_settings() };
    let plain = build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let (_, options) = call(&plain, Method::GET, "/api/auth/options", None, None).await;
    assert_eq!((options["data"]["demo"].clone(), options["data"]["demo_accounts"].clone()), (json!(false), json!([])));
}

#[tokio::test]
async fn published_accounts_cannot_be_taken_over() {
    let app = demo_app().await;
    let admin = login(&app, "admin").await;
    let demo_token = login(&app, "demo").await;
    let demo = user_id(&app, &admin, "demo").await;

    let change = json!({"old_password": "123456", "new_password": "hijacked1"});
    let (status, body) = call(&app, Method::PUT, "/api/auth/password", Some(&admin), Some(change.clone())).await;
    refused(status, &body, "own password");
    let (status, body) = call(&app, Method::PUT, "/api/auth/password", Some(&demo_token), Some(change)).await;
    refused(status, &body, "demo's own password");
    let profile = json!({"nickname": "pwned"});
    let (status, body) = call(&app, Method::PUT, "/api/auth/profile", Some(&admin), Some(profile)).await;
    refused(status, &body, "own profile");

    let uri = format!("/api/users/{demo}/password");
    let (status, body) = call(&app, Method::PUT, &uri, Some(&admin), Some(json!({"password": "hijacked1"}))).await;
    refused(status, &body, "reset demo's password");
    let edit = json!({"nickname": "x", "enabled": false, "role_ids": []});
    let (status, body) = call(&app, Method::PUT, &format!("/api/users/{demo}"), Some(&admin), Some(edit)).await;
    refused(status, &body, "edit demo");
    let (status, body) = call(&app, Method::DELETE, &format!("/api/users/{demo}"), Some(&admin), None).await;
    refused(status, &body, "delete demo");
    let off = json!({"ids": [demo], "enabled": false});
    let (status, body) = call(&app, Method::PUT, "/api/users/status", Some(&admin), Some(off)).await;
    refused(status, &body, "disable demo");
    let (status, body) = call(&app, Method::DELETE, "/api/users", Some(&admin), Some(json!({"ids": [demo]}))).await;
    refused(status, &body, "bulk delete demo");

    // Both still sign in with the published password.
    login(&app, "admin").await;
    login(&app, "demo").await;
}

#[tokio::test]
async fn other_accounts_stay_editable() {
    let app = demo_app().await;
    let admin = login(&app, "admin").await;
    let new = json!({"username": "eve", "password": "eve-pass-1", "nickname": "Eve"});
    let (status, body) = call(&app, Method::POST, "/api/users", Some(&admin), Some(new)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let eve = user_id(&app, &admin, "eve").await;
    let uri = format!("/api/users/{eve}/password");
    let (status, body) = call(&app, Method::PUT, &uri, Some(&admin), Some(json!({"password": "eve-pass-2"}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let off = json!({"ids": [eve], "enabled": false});
    let (status, body) = call(&app, Method::PUT, "/api/users/status", Some(&admin), Some(off)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = call(&app, Method::DELETE, "/api/users", Some(&admin), Some(json!({"ids": [eve]}))).await;
    assert_eq!(status, StatusCode::OK, "body forwarded intact: {body}");
}

#[tokio::test]
async fn risky_writes_are_refused() {
    let app = demo_app().await;
    let admin = login(&app, "admin").await;

    let (_, cfg) = call(&app, Method::GET, "/api/system/config", Some(&admin), None).await;
    let mut next = cfg["data"].clone();
    next["single_login"] = json!(true);
    let (status, body) = call(&app, Method::PUT, "/api/system/config", Some(&admin), Some(next)).await;
    refused(status, &body, "system settings");

    let (status, body) = upload(&app, "/api/files", &admin, "a.png", b"\x89PNG").await;
    refused(status, &body, "media upload");
    let (status, body) = upload(&app, "/api/auth/avatar", &admin, "a.png", b"\x89PNG").await;
    refused(status, &body, "avatar upload");
    let chunked = json!({"name": "a.zip", "size": 10, "chunk_size": 5_242_880});
    let (status, body) = call(&app, Method::POST, "/api/files/chunked", Some(&admin), Some(chunked)).await;
    refused(status, &body, "chunked upload");

    let token = json!({"name": "ci", "expires_days": 30});
    let (status, body) = call(&app, Method::POST, "/api/api-tokens", Some(&admin), Some(token)).await;
    refused(status, &body, "API token");
    let (status, body) =
        call(&app, Method::POST, "/api/system/mail/test", Some(&admin), Some(json!({"to": "a@b.c"}))).await;
    refused(status, &body, "test mail");
    let (status, body) = call(&app, Method::POST, "/api/ai/forms", Some(&admin), Some(json!({"prompt": "x"}))).await;
    refused(status, &body, "AI");
    let (status, body) = call(&app, Method::POST, "/api/system/bundle", Some(&admin), Some(json!({}))).await;
    refused(status, &body, "bundle import");
    let (status, body) = call(&app, Method::POST, "/api/codegen/write", Some(&admin), Some(json!({}))).await;
    refused(status, &body, "codegen write");

    // Reading and everyday CRUD still work.
    let (status, _) = call(&app, Method::GET, "/api/system/config", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    let dept = json!({"name": "Demo dept", "sort": 1});
    let (status, body) = call(&app, Method::POST, "/api/departments", Some(&admin), Some(dept)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn mcp_calls_pass_the_same_guard() {
    let app = demo_app().await;
    let admin = login(&app, "admin").await;
    let change = json!({"old_password": "123456", "new_password": "hijacked1"});
    let rpc = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "call_endpoint", "arguments": {"method": "PUT", "path": "/api/auth/password", "body": change}},
    });
    let (status, body) = call(&app, Method::POST, "/api/mcp", Some(&admin), Some(rpc)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text = body["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("HTTP 403") && text.contains("demo"), "{text}");
    login(&app, "admin").await;
}
