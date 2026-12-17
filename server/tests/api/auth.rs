//! Sign-in, sessions, password reset and API tokens.

use axum::http::{Method, StatusCode};
use rusteck_server::auth::Jwt;
use serde_json::{Value, json};

use crate::common::*;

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
        rusteck_server::Settings { security, ..test_settings() },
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

/// What was mailed, once there is any: mail goes through the task queue.
async fn mailed(mailer: &rusteck_server::mail::Mailer) -> Vec<rusteck_server::mail::Sent> {
    for _ in 0..100 {
        if !mailer.outbox().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    mailer.outbox()
}

#[tokio::test]
async fn password_reset_by_mailed_code() {
    let mailer = std::sync::Arc::new(rusteck_server::mail::Mailer::memory("rusteck <noreply@example.com>"));
    let settings = rusteck_server::Settings { mailer: Some(mailer.clone()), ..test_settings_with_queue() };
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
    let outbox = mailed(&mailer).await;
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
    let settings = rusteck_server::Settings { mailer: Some(mailer.clone()), ..test_settings_with_queue() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let profile = json!({"nickname": "Administrator", "email": "admin@example.com", "phone": null});
    call(&app, Method::PUT, "/api/auth/profile", Some(&admin), Some(profile)).await;
    call(&app, Method::POST, "/api/auth/forgot", None, Some(json!({"email": "admin@example.com"}))).await;
    let code: String = mailed(&mailer).await[0].body.split("code is ").nth(1).unwrap().chars().take(6).collect();
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let reset = |code: &str| json!({"email": "admin@example.com", "code": code, "password": "whatever-new"});
    for _ in 0..5 {
        call(&app, Method::POST, "/api/auth/reset", None, Some(reset(wrong))).await;
    }
    let (status, _) = call(&app, Method::POST, "/api/auth/reset", None, Some(reset(&code))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "five misses burn the code");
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
