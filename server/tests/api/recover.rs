//! "Forgot password?" (`/api/auth/forgot`) beyond the happy path in `auth::password_reset_by_mailed_code`:
//! the answer never tells whether an address has an account, mails are rate-limited per address
//! and requests per client address,
//! and the endpoint is closed when mail or setup isn't there.

use std::sync::Arc;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use rusteck_server::{auth::Jwt, mail::Mailer};
use serde_json::{Value, json};

use crate::common::*;

async fn with_mail() -> (Router, Arc<Mailer>) {
    let mailer = Arc::new(Mailer::memory("rusteck <noreply@example.com>"));
    let settings = rusteck_server::Settings { mailer: Some(mailer.clone()), ..test_settings_with_queue() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();
    (app, mailer)
}

async fn forgot(app: &Router, email: &str) -> (StatusCode, Value) {
    call(app, Method::POST, "/api/auth/forgot", None, Some(json!({"email": email}))).await
}

/// Creates `username` with an email address.
async fn set_email(app: &Router, admin: &str, username: &str, email: &str, enabled: bool) {
    let user = json!({"username": username, "password": "12345678", "nickname": username, "email": email,
        "enabled": enabled, "role_ids": []});
    let (status, body) = call(app, Method::POST, "/api/users", Some(admin), Some(user)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Waits for the queue to deliver, then a little longer so a mail that shouldn't come has had time to.
async fn settle(mailer: &Mailer, expect: usize) -> usize {
    for _ in 0..60 {
        if mailer.outbox().len() >= expect {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    mailer.outbox().len()
}

#[tokio::test]
async fn the_answer_does_not_reveal_accounts() {
    let (app, mailer) = with_mail().await;
    let admin = login(&app, "admin").await;
    set_email(&app, &admin, "alice", "alice@example.com", true).await;
    set_email(&app, &admin, "off", "off@example.com", false).await;
    set_email(&app, &admin, "twin1", "twin@example.com", true).await;
    set_email(&app, &admin, "twin2", "TWIN@example.com", true).await;

    let known = forgot(&app, "alice@example.com").await;
    assert_eq!(known.0, StatusCode::OK, "{}", known.1);
    // Unknown, disabled, shared by two accounts, empty, not an address: all answer exactly the same.
    for email in ["nobody@example.com", "off@example.com", "twin@example.com", "", "   ", "not an address", "alice"] {
        assert_eq!(forgot(&app, email).await, known, "{email:?}");
    }
    assert_eq!(settle(&mailer, 1).await, 1, "only alice gets a mail");
    assert_eq!(mailer.outbox()[0].to, "alice@example.com");

    // A code goes with its address: it can't reset anyone else's password.
    let code: String = mailer.outbox()[0].body.split("code is ").nth(1).unwrap().chars().take(6).collect();
    let reset = |email: &str, code: &str, password: &str| json!({"email": email, "code": code, "password": password});
    for email in ["nobody@example.com", "twin@example.com"] {
        let (status, _) =
            call(&app, Method::POST, "/api/auth/reset", None, Some(reset(email, &code, "new-password"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{email}");
    }
    // A too-short password is refused before the code is used up.
    let (status, _) =
        call(&app, Method::POST, "/api/auth/reset", None, Some(reset("alice@example.com", &code, "123"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) =
        call(&app, Method::POST, "/api/auth/reset", None, Some(reset("ALICE@example.com ", &code, "new-password")))
            .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    login_with(&app, "alice", "new-password").await;
}

#[tokio::test]
async fn one_mail_a_minute_per_address() {
    let (app, mailer) = with_mail().await;
    let admin = login(&app, "admin").await;
    set_email(&app, &admin, "alice", "alice@example.com", true).await;
    set_email(&app, &admin, "bob", "bob@example.com", true).await;

    let first = forgot(&app, "alice@example.com").await;
    // Repeats in any spelling of the address answer the same and send nothing more.
    for email in ["alice@example.com", " Alice@Example.COM ", "ALICE@EXAMPLE.COM"] {
        assert_eq!(forgot(&app, email).await, first, "{email}");
    }
    // Unknown addresses are throttled the same way, so timing the limit tells nothing either.
    for _ in 0..3 {
        assert_eq!(forgot(&app, "ghost@example.com").await, first);
    }
    // Another address has its own allowance.
    forgot(&app, "bob@example.com").await;
    assert_eq!(settle(&mailer, 2).await, 2);
    let mut to: Vec<String> = mailer.outbox().into_iter().map(|m| m.to).collect();
    to.sort();
    assert_eq!(to, ["alice@example.com", "bob@example.com"]);

    // The throttled repeat didn't replace the code that was mailed.
    let code: String = mailer
        .outbox()
        .into_iter()
        .find(|m| m.to == "alice@example.com")
        .unwrap()
        .body
        .split("code is ")
        .nth(1)
        .unwrap()
        .chars()
        .take(6)
        .collect();
    let reset = json!({"email": "alice@example.com", "code": code, "password": "brand-new"});
    let (status, body) = call(&app, Method::POST, "/api/auth/reset", None, Some(reset)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn closed_without_mail_or_before_setup() {
    let app = app().await;
    let (_, options) = call(&app, Method::GET, "/api/auth/options", None, None).await;
    assert_eq!(options["data"]["password_reset"], false);
    let (status, body) = forgot(&app, "admin@example.com").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["msg"].as_str().unwrap().contains("not set up"), "{body}");
    let reset = json!({"email": "admin@example.com", "code": "000000", "password": "whatever-new"});
    assert_eq!(call(&app, Method::POST, "/api/auth/reset", None, Some(reset.clone())).await.0, StatusCode::BAD_REQUEST);

    let mailer = Arc::new(Mailer::memory("noreply@example.com"));
    let settings = rusteck_server::Settings { mailer: Some(mailer.clone()), ..test_settings_pending_setup() };
    let pending = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();
    assert_eq!(forgot(&pending, "admin@example.com").await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&pending, Method::POST, "/api/auth/reset", None, Some(reset)).await.0, StatusCode::FORBIDDEN);
    assert!(mailer.outbox().is_empty());
}

async fn login_with(app: &Router, username: &str, password: &str) {
    let (status, body) =
        call(app, Method::POST, "/api/auth/login", None, Some(json!({"username": username, "password": password})))
            .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// A request as it arrives over the network: from socket address `peer`, maybe with `X-Forwarded-For`.
async fn forgot_from(app: &Router, peer: &str, xff: Option<&str>, email: &str) -> StatusCode {
    use axum::{body::Body, extract::ConnectInfo, http::Request};
    use tower::ServiceExt;
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/forgot")
        .header("content-type", "application/json")
        .extension(ConnectInfo(std::net::SocketAddr::new(peer.parse().unwrap(), 40000)));
    if let Some(v) = xff {
        req = req.header("x-forwarded-for", v);
    }
    let body = Body::from(json!({"email": email}).to_string());
    app.clone().oneshot(req.body(body).unwrap()).await.unwrap().status()
}

/// Requests are limited per client address too, whatever addresses they name, with the client
/// address resolved through `TRUSTED_PROXIES` as for logins.
#[tokio::test]
async fn requests_are_limited_per_client_address() {
    use rusteck_server::api::recover::FORGOTS_PER_IP;
    let mailer = Arc::new(Mailer::memory("rusteck <noreply@example.com>"));
    let trusted_proxies = rusteck_server::client::TrustedProxies::parse("10.0.0.2").unwrap();
    let settings = rusteck_server::Settings { mailer: Some(mailer), trusted_proxies, ..test_settings() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();

    for i in 0..FORGOTS_PER_IP {
        assert_eq!(forgot_from(&app, "203.0.113.9", None, &format!("u{i}@example.com")).await, StatusCode::OK);
    }
    assert_eq!(forgot_from(&app, "203.0.113.9", None, "new@example.com").await, StatusCode::TOO_MANY_REQUESTS);
    // A forged header from an untrusted peer changes nothing.
    let forged = forgot_from(&app, "203.0.113.9", Some("198.51.100.1"), "new@example.com").await;
    assert_eq!(forged, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(forgot_from(&app, "203.0.113.10", None, "new@example.com").await, StatusCode::OK, "another client");

    // Behind the trusted proxy, each forwarded client has its own count, and the proxy none.
    for i in 0..FORGOTS_PER_IP {
        let status = forgot_from(&app, "10.0.0.2", Some("198.51.100.7"), &format!("p{i}@example.com")).await;
        assert_eq!(status, StatusCode::OK);
    }
    let status = forgot_from(&app, "10.0.0.2", Some("198.51.100.7"), "more@example.com").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let status = forgot_from(&app, "10.0.0.2", Some("198.51.100.8"), "more@example.com").await;
    assert_eq!(status, StatusCode::OK, "another client behind the same proxy");
}
