//! User management.

use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn batch_user_status_and_delete() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, created) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "amy", "password": "12345678", "nickname": ""})),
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
            vec!["weak".into(), "".into(), "".into(), "1234567".into(), "".into()],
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

/// One rule everywhere a password is set: at least eight characters, counted as characters.
#[tokio::test]
async fn every_password_entry_needs_eight_characters() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let seven = "1234567";
    let user = |name: &str, password: &str| json!({"username": name, "password": password, "nickname": ""});

    let (status, body) = call(&app, Method::POST, "/api/users", Some(&admin), Some(user("u7", seven))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "create: {body}");
    let (status, body) =
        call(&app, Method::POST, "/api/users", Some(&admin), Some(user("u8", "密码密码密码密码"))).await;
    assert_eq!(status, StatusCode::OK, "eight CJK characters are enough: {body}");
    let id = body["data"].as_i64().unwrap();

    let reset = |p: &str| json!({"password": p});
    let uri = format!("/api/users/{id}/password");
    let (status, _) = call(&app, Method::PUT, &uri, Some(&admin), Some(reset(seven))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "admin reset");
    let (status, _) = call(&app, Method::PUT, &uri, Some(&admin), Some(reset("12345678"))).await;
    assert_eq!(status, StatusCode::OK);

    let u8 = login(&app, "u8").await;
    let change = |p: &str| json!({"old_password": "12345678", "new_password": p});
    let (status, _) = call(&app, Method::PUT, "/api/auth/password", Some(&u8), Some(change(seven))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "own change");

    let tenant = |p: &str| json!({"code": "pw", "name": "Pw", "admin_username": "pw_admin", "admin_password": p});
    let (status, _) = call(&app, Method::POST, "/api/tenants", Some(&admin), Some(tenant(seven))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "tenant admin");
    let (status, body) = call(&app, Method::POST, "/api/tenants", Some(&admin), Some(tenant("12345678"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// `%`, `_` and the escape character `!` in a search match only themselves.
#[tokio::test]
async fn keyword_wildcards_match_literally() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    for (username, nickname) in [
        ("like1", "50% off"),
        ("like2", "500 off"),
        ("like3", "a_b"),
        ("like4", "axb"),
        ("like5", "wow!"),
        ("like6", r"back\slash"),
    ] {
        let body = json!({"username": username, "password": "12345678", "nickname": nickname});
        let (status, res) = call(&app, Method::POST, "/api/users", Some(&admin), Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{res}");
    }
    let found = |keyword: &'static str| {
        let app = app.clone();
        let admin = admin.clone();
        async move {
            let uri = format!("/api/users?page_size=100&keyword={}", urlencode(keyword));
            let (_, res) = call(&app, Method::GET, &uri, Some(&admin), None).await;
            let mut names: Vec<String> = res["data"]["list"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| u["username"].as_str().unwrap().to_owned())
                .collect();
            names.sort();
            names
        }
    };
    assert_eq!(found("50%").await, ["like1"]);
    assert_eq!(found("%").await, ["like1"]);
    assert_eq!(found("a_b").await, ["like3"]);
    assert_eq!(found("_").await, ["like3"]);
    assert_eq!(found("!").await, ["like5"]);
    assert_eq!(found(r"\").await, ["like6"]);
    assert_eq!(found("like").await.len(), 6, "plain words still match anywhere");
}

fn urlencode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
