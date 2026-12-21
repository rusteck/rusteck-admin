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

    let change = json!({"old_password": "123456", "new_password": "87654321"});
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

async fn app_with(security: rusteck_server::security::Security, redis_url: Option<String>) -> axum::Router {
    app_behind(security, redis_url, "").await
}

/// [`app_with`] behind reverse proxies at `trusted` (`TRUSTED_PROXIES`).
async fn app_behind(
    security: rusteck_server::security::Security,
    redis_url: Option<String>,
    trusted: &str,
) -> axum::Router {
    let trusted_proxies = rusteck_server::client::TrustedProxies::parse(trusted).unwrap();
    let settings = rusteck_server::Settings { security, redis_url, trusted_proxies, ..test_settings() };
    rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap()
}

/// A login as it arrives over the network: from socket address `peer`, maybe with `X-Forwarded-For`.
async fn login_from(
    app: &axum::Router,
    peer: &str,
    xff: Option<&str>,
    user: &str,
    password: &str,
) -> (StatusCode, Value) {
    use axum::{body::Body, extract::ConnectInfo, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header("content-type", "application/json")
        .extension(ConnectInfo(std::net::SocketAddr::new(peer.parse().unwrap(), 40000)));
    if let Some(v) = xff {
        req = req.header("x-forwarded-for", v);
    }
    let body = Body::from(json!({"username": user, "password": password}).to_string());
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Fires `n` wrong-password logins at once; returns how many were answered 400 and 429.
async fn concurrent_failures(app: &axum::Router, n: usize, user: impl Fn(usize) -> String) -> (usize, usize) {
    let tasks: Vec<_> = (0..n)
        .map(|i| {
            let (app, user) = (app.clone(), user(i));
            tokio::spawn(async move { login_from(&app, "203.0.113.50", None, &user, "wrong").await.0 })
        })
        .collect();
    let statuses: Vec<StatusCode> = futures::future::join_all(tasks).await.into_iter().map(Result::unwrap).collect();
    let count = |s| statuses.iter().filter(|&&x| x == s).count();
    assert_eq!(count(StatusCode::BAD_REQUEST) + count(StatusCode::TOO_MANY_REQUESTS), n, "{statuses:?}");
    (count(StatusCode::BAD_REQUEST), count(StatusCode::TOO_MANY_REQUESTS))
}

fn security(max_user: u32, max_ip: u32) -> rusteck_server::security::Security {
    rusteck_server::security::Security {
        captcha_after_failures: None,
        max_login_failures: max_user,
        max_ip_login_failures: max_ip,
        ..Default::default()
    }
}

/// Concurrent guesses each take their own count: no more than the limit get a password check.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_failures_lock_exactly_at_the_limit() {
    let app = app_with(security(5, 0), None).await;
    assert_eq!(concurrent_failures(&app, 20, |_| "demo".into()).await, (5, 15));
    let (status, body) = login_from(&app, "203.0.113.51", None, "demo", "123456").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    // Locked answers didn't pile up as failures on other usernames.
    login(&app, "admin").await;
}

/// Same through Redis (`TEST_REDIS_URL`), where several instances share the counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_failures_lock_exactly_at_the_limit_with_redis() {
    let Ok(redis_url) = std::env::var("TEST_REDIS_URL") else { return };
    let app = app_with(security(5, 0), Some(redis_url)).await;
    // A fresh (unknown) username so reruns against the same Redis start from zero; unknown names
    // count like known ones.
    let name = format!("race{}", uuid::Uuid::new_v4().simple());
    assert_eq!(concurrent_failures(&app, 20, |_| name.clone()).await, (5, 15));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn failures_are_limited_per_address() {
    let app = app_with(security(100, 3), None).await;
    // Different usernames, from one direct client that forges X-Forwarded-For each time.
    for i in 0..3 {
        let (status, _) = login_from(&app, "203.0.113.5", Some(&format!("9.9.9.{i}")), &format!("u{i}"), "x").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, body) = login_from(&app, "203.0.113.5", Some("9.9.9.99"), "demo", "123456").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["msg"], "too many failed logins from this address; try again in 15 minutes");
    let (status, _) = login_from(&app, "203.0.113.6", None, "demo", "123456").await;
    assert_eq!(status, StatusCode::OK, "other addresses are unaffected");

    // A private peer isn't trusted by itself: its forwarded hops don't split the count.
    let (status, _) = login_from(&app, "10.0.0.3", Some("7.7.7.7"), "q", "x").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for i in 0..2 {
        let (status, _) = login_from(&app, "10.0.0.3", Some(&format!("7.7.7.{i}")), "q", "x").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = login_from(&app, "10.0.0.3", Some("8.8.8.8"), "demo", "123456").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "counted against the peer, not the forged hops");

    // Behind a trusted reverse proxy the hop it appended counts; prepended ones are ignored.
    let app = app_behind(security(100, 3), None, "10.0.0.0/8").await;
    for i in 0..3 {
        let xff = format!("6.6.6.{i}, 198.51.100.7");
        assert_eq!(login_from(&app, "10.0.0.2", Some(&xff), &format!("p{i}"), "x").await.0, StatusCode::BAD_REQUEST);
    }
    let (status, _) = login_from(&app, "10.0.0.2", Some("1.1.1.1, 198.51.100.7"), "demo", "123456").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let (status, _) = login_from(&app, "10.0.0.2", Some("198.51.100.8"), "demo", "123456").await;
    assert_eq!(status, StatusCode::OK);
    // The login log records the same address the limit used, never a forged hop.
    let admin = login(&app, "admin").await;
    let (_, logs) = call(&app, Method::GET, "/api/login-logs?page_size=100", Some(&admin), None).await;
    let ips: Vec<&str> = logs["data"]["list"].as_array().unwrap().iter().filter_map(|l| l["ip"].as_str()).collect();
    assert!(ips.contains(&"198.51.100.8") && ips.contains(&"198.51.100.7"), "{ips:?}");
    assert!(!ips.iter().any(|ip| ip.starts_with("6.6.6.") || *ip == "1.1.1.1"), "{ips:?}");

    // Concurrent guesses from one address can't overshoot either.
    let app = app_with(security(100, 3), None).await;
    assert_eq!(concurrent_failures(&app, 12, |i| format!("c{i}")).await, (3, 9));
}

/// An unknown username is hashed like a wrong password, so timing doesn't reveal which exist.
#[tokio::test]
async fn unknown_usernames_cost_a_password_check() {
    let app = app_with(security(0, 0), None).await;
    let time = |user: &'static str| {
        let app = app.clone();
        async move {
            let start = std::time::Instant::now();
            assert_eq!(login_from(&app, "203.0.113.7", None, user, "wrong").await.0, StatusCode::BAD_REQUEST);
            start.elapsed()
        }
    };
    time("demo").await; // warm up (the dummy hash is made on first use)
    time("nobody").await;
    let (mut known, mut unknown) = (Vec::new(), Vec::new());
    for _ in 0..5 {
        known.push(time("demo").await);
        unknown.push(time("nobody").await);
    }
    known.sort_unstable();
    unknown.sort_unstable();
    // Without the dummy check an unknown name skips Argon2 and answers many times faster.
    assert!(unknown[2] * 3 >= known[2], "unknown {:?} vs known {:?}", unknown[2], known[2]);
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

/// Captchas are public, so each address may only fetch so many: a flood can't fill the store.
#[tokio::test]
async fn captchas_are_limited_per_address() {
    use axum::{body::Body, extract::ConnectInfo, http::Request};
    use tower::ServiceExt;
    let app = app_with(security(0, 0), None).await;
    let fetch = |peer: &'static str| {
        let app = app.clone();
        async move {
            let req = Request::get("/api/auth/captcha")
                .extension(ConnectInfo(std::net::SocketAddr::new(peer.parse().unwrap(), 40000)))
                .header("x-forwarded-for", "9.9.9.9")
                .body(Body::empty())
                .unwrap();
            app.oneshot(req).await.unwrap().status()
        }
    };
    for _ in 0..rusteck_server::api::auth::CAPTCHAS_PER_MINUTE {
        assert_eq!(fetch("203.0.113.70").await, StatusCode::OK);
    }
    assert_eq!(fetch("203.0.113.70").await, StatusCode::TOO_MANY_REQUESTS, "forged hops don't help");
    assert_eq!(fetch("203.0.113.71").await, StatusCode::OK, "other addresses are unaffected");
}

/// The lock screen's password check is not a sign-in: the token stays, nothing reaches the login
/// log or the username's login limits, other sessions live on under single sign-in, and wrong
/// passwords have a limit of their own.
#[tokio::test]
async fn unlock_checks_the_password_without_signing_in() {
    use rusteck_server::api::auth::UNLOCK_MAX_FAILURES;
    let security = rusteck_server::security::Security {
        captcha_after_failures: Some(2),
        max_login_failures: 3,
        single_login: true,
        ..Default::default()
    };
    let app = app_with(security, None).await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let logged = || async {
        let (_, logs) = call(&app, Method::GET, "/api/login-logs", Some(&admin), None).await;
        logs["data"]["total"].as_u64().unwrap()
    };
    let before = logged().await;
    let unlock = |token: Option<&'static str>, password: &'static str| {
        let app = app.clone();
        async move { call(&app, Method::POST, "/api/auth/unlock", token, Some(json!({"password": password}))).await }
    };
    let demo: &'static str = Box::leak(demo.into_boxed_str());

    assert_eq!(unlock(None, "123456").await.0, StatusCode::UNAUTHORIZED);
    for _ in 0..3 {
        let (status, body) = unlock(Some(demo), "wrong").await;
        assert_eq!((status, body["msg"].as_str()), (StatusCode::BAD_REQUEST, Some("wrong password")));
    }
    let (status, body) = unlock(Some(demo), "123456").await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(demo), None).await.0, StatusCode::OK, "same token");
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await.0, StatusCode::OK);
    assert_eq!(logged().await, before, "no login log entries");

    // The success cleared the count; past the limit even the right password is refused.
    for _ in 0..UNLOCK_MAX_FAILURES {
        assert_eq!(unlock(Some(demo), "wrong").await.0, StatusCode::BAD_REQUEST);
    }
    assert_eq!(unlock(Some(demo), "123456").await.0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(logged().await, before);

    // Thirteen wrong unlocks, yet signing in needs no captcha and isn't locked out.
    let (status, body) =
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "demo", "password": "123456"})))
            .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// An API token has no screen to unlock.
#[tokio::test]
async fn api_tokens_cannot_unlock() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = json!({"name": "ci", "user_id": 1, "expires_days": 1});
    let (status, made) = call(&app, Method::POST, "/api/api-tokens", Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let token = made["data"]["token"].as_str().unwrap();
    let (status, _) =
        call(&app, Method::POST, "/api/auth/unlock", Some(token), Some(json!({"password": "123456"}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
