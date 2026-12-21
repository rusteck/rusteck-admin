//! System Settings (`/api/system/config`, `/api/system/mail`) beyond the restart check in
//! `system::system_settings_apply_at_once_and_persist`: every bound, who may change them,
//! what each one does, and a bad saved value.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use rusteck_server::auth::Jwt;
use serde_json::{Value, json};

use crate::common::*;

async fn current(app: &Router, admin: &str) -> Value {
    let (status, cfg) = call(app, Method::GET, "/api/system/config", Some(admin), None).await;
    assert_eq!(status, StatusCode::OK, "{cfg}");
    cfg["data"].clone()
}

async fn save(app: &Router, admin: &str, cfg: &Value) -> StatusCode {
    call(app, Method::PUT, "/api/system/config", Some(admin), Some(cfg.clone())).await.0
}

#[tokio::test]
async fn every_setting_is_bounded() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let base = current(&app, &admin).await;
    // (field, lowest allowed, highest allowed, just below, just above)
    let bounds: &[(&str, i64, i64, i64, i64)] = &[
        ("captcha_after_failures", -1, 20, -2, 21),
        ("max_login_failures", 0, 100, -1, 101),
        ("lockout_minutes", 1, 1440, 0, 1441),
        ("session_hours", 1, 720, 0, 721),
        ("upload_max_mb", 1, 4096, 0, 4097),
    ];
    for &(field, low, high, below, above) in bounds {
        for (value, ok) in [(low, true), (high, true), (below, false), (above, false)] {
            let mut cfg = base.clone();
            cfg[field] = json!(value);
            let status = save(&app, &admin, &cfg).await;
            assert_eq!(status.is_success(), ok, "{field} = {value}: {status}");
            if ok {
                assert_eq!(current(&app, &admin).await[field], value, "{field} saved as sent");
            }
        }
    }
    // Wrong shapes are refused before anything is saved.
    let after = current(&app, &admin).await;
    let mut cfg = after.clone();
    cfg["single_login"] = json!("yes");
    assert!(save(&app, &admin, &cfg).await.is_client_error());
    let mut cfg = after.clone();
    cfg.as_object_mut().unwrap().remove("session_hours");
    assert!(save(&app, &admin, &cfg).await.is_client_error());
    assert_eq!(current(&app, &admin).await, after);
}

#[tokio::test]
async fn only_administrators_see_or_change_settings() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let cfg = current(&app, &admin).await;
    for (method, uri, body) in [
        (Method::GET, "/api/system/config", None),
        (Method::PUT, "/api/system/config", Some(cfg.clone())),
        (Method::GET, "/api/system/mail", None),
        (Method::POST, "/api/system/mail/test", Some(json!({"to": "a@example.com"}))),
    ] {
        assert_eq!(call(&app, method.clone(), uri, None, body.clone()).await.0, StatusCode::UNAUTHORIZED, "{uri}");
        assert_eq!(call(&app, method, uri, Some(&demo), body).await.0, StatusCode::FORBIDDEN, "{uri}");
    }
}

#[tokio::test]
async fn settings_change_sessions_and_logins() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let mut cfg = current(&app, &admin).await;

    // Session length applies to tokens issued from now on.
    cfg["session_hours"] = json!(5);
    // Never a captcha, never a lockout.
    cfg["captcha_after_failures"] = json!(-1);
    cfg["max_login_failures"] = json!(0);
    assert_eq!(save(&app, &admin, &cfg).await, StatusCode::OK);
    let (_, res) =
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "demo", "password": "123456"})))
            .await;
    let claims = Jwt::new("test-secret", 1).verify(res["data"]["token"].as_str().unwrap()).unwrap();
    assert_eq!(claims.exp - claims.iat, 5 * 3600);
    let (_, options) = call(&app, Method::GET, "/api/auth/options", None, None).await;
    assert_ne!(options["data"]["captcha_always"], true);
    let wrong = json!({"username": "demo", "password": "nope"});
    for _ in 0..12 {
        assert_eq!(
            call(&app, Method::POST, "/api/auth/login", None, Some(wrong.clone())).await.0,
            StatusCode::BAD_REQUEST
        );
    }
    login(&app, "demo").await;

    // A lockout after two failures, then single sign-in: a new login ends the older session.
    cfg["max_login_failures"] = json!(2);
    cfg["single_login"] = json!(true);
    assert_eq!(save(&app, &admin, &cfg).await, StatusCode::OK);
    let first = login(&app, "admin").await;
    let second = login(&app, "admin").await;
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(&first), None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(call(&app, Method::GET, "/api/auth/me", Some(&second), None).await.0, StatusCode::OK);
    for _ in 0..2 {
        call(&app, Method::POST, "/api/auth/login", None, Some(wrong.clone())).await;
    }
    let (status, _) =
        call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": "demo", "password": "123456"})))
            .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "locked after two failures");
}

#[tokio::test]
async fn a_bad_saved_value_is_ignored_at_startup() {
    let db = test_db().await;
    let app = rusteck_server::build_app_with(db.clone(), Jwt::new("test-secret", 24), test_settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    let defaults = current(&app, &admin).await;
    // Written straight to the database (the API checks every way in), e.g. by hand or an old version.
    let bad = json!({"session_hours": 0, "captcha_after_failures": 0, "max_login_failures": 1,
        "lockout_minutes": 1, "single_login": true, "upload_max_mb": 1});
    rusteck_server::api::sysconfig::save(&db, bad.to_string()).await.unwrap();
    let again = rusteck_server::build_app_with(db, Jwt::new("test-secret", 24), test_settings()).await.unwrap();
    assert_eq!(current(&again, &admin).await, defaults, "starts on the environment's values");
}

#[tokio::test]
async fn mail_status_and_test_mail() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, status) = call(&app, Method::GET, "/api/system/mail", Some(&admin), None).await;
    assert_eq!(status["data"], json!({"configured": false, "host": null, "from": null}));
    let (code, body) =
        call(&app, Method::POST, "/api/system/mail/test", Some(&admin), Some(json!({"to": "a@example.com"}))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(body["msg"].as_str().unwrap().contains("SMTP_HOST"), "{body}");

    let mailer = std::sync::Arc::new(rusteck_server::mail::Mailer::memory("rusteck <noreply@example.com>"));
    let settings = rusteck_server::Settings { mailer: Some(mailer.clone()), ..test_settings() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, status) = call(&app, Method::GET, "/api/system/mail", Some(&admin), None).await;
    assert_eq!(status["data"]["configured"], true);
    assert!(status["data"]["from"].as_str().unwrap().contains("noreply@example.com"), "{status}");
    let (code, body) =
        call(&app, Method::POST, "/api/system/mail/test", Some(&admin), Some(json!({"to": " ops@example.com "}))).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let sent = mailer.outbox();
    assert_eq!((sent.len(), sent[0].to.as_str()), (1, "ops@example.com"));
    let (code, _) =
        call(&app, Method::POST, "/api/system/mail/test", Some(&admin), Some(json!({"to": "not an address"}))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "the mailer's error comes back");
}

/// The parameter list can't write the settings or the setup flag around their checks.
#[tokio::test]
async fn the_parameter_list_cannot_write_server_owned_keys() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let param = |key: &str, value: &str| json!({"key": key, "name": key, "value": value, "public": false});
    let bad_settings = json!({"session_hours": 0, "upload_max_mb": 1}).to_string();
    for (key, value) in [("system.config", bad_settings.as_str()), ("system.initialized", "false")] {
        let (status, body) = call(&app, Method::POST, "/api/params", Some(&admin), Some(param(key, value))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "create {key}: {body}");
    }

    // Saved the checked way, it shows in the list but stays out of reach there.
    let mut cfg = current(&app, &admin).await;
    cfg["session_hours"] = json!(12);
    assert_eq!(save(&app, &admin, &cfg).await, StatusCode::OK);
    let (_, list) = call(&app, Method::GET, "/api/params?page_size=100", Some(&admin), None).await;
    let id_of = |key: &str| {
        list["data"]["list"].as_array().unwrap().iter().find(|p| p["key"] == key).map(|p| p["id"].as_i64().unwrap())
    };
    let (settings, initialized) = (id_of("system.config").unwrap(), id_of("system.initialized").unwrap());
    for id in [settings, initialized] {
        let uri = format!("/api/params/{id}");
        let (status, _) = call(&app, Method::PUT, &uri, Some(&admin), Some(param("system.config", "{}"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "edit");
        let (status, _) = call(&app, Method::PUT, &uri, Some(&admin), Some(param("renamed", "x"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "rename");
        let (status, _) = call(&app, Method::DELETE, "/api/params", Some(&admin), Some(json!({"ids": [id]}))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "delete");
    }
    // Nor can an ordinary parameter be renamed onto one.
    let (_, made) = call(&app, Method::POST, "/api/params", Some(&admin), Some(param("site.motto", "hi"))).await;
    let uri = format!("/api/params/{}", made["data"].as_i64().unwrap());
    let (status, _) = call(&app, Method::PUT, &uri, Some(&admin), Some(param("system.initialized", "false"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(current(&app, &admin).await["session_hours"], 12);
    let (status, _) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK, "still set up");
}
