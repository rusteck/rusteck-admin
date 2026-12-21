//! Setup, settings, dictionaries, several instances.

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rusteck_server::auth::Jwt;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::common::*;

/// A writable code generator outside development shows on the server monitor.
#[tokio::test]
async fn server_monitor_warns_about_codegen_root_outside_development() {
    let settings = rusteck_server::Settings { codegen_root: Some(std::env::temp_dir()), ..test_settings() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let (status, body) = call(&app, Method::GET, "/api/system/server", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    let warnings = body["data"]["warnings"].as_array().unwrap();
    if rusteck_server::codegen::is_dev() {
        assert!(warnings.is_empty(), "RUSTECK_DEV=1 on a debug build is development: {warnings:?}");
    } else {
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].as_str().unwrap().contains("CODEGEN_ROOT"), "{warnings:?}");
    }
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
    assert_eq!(body["data"]["warnings"], json!([]), "nothing to warn about by default");

    let demo = login(&app, "demo").await;
    let (status, _) = call(&app, Method::GET, "/api/system/server", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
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

#[tokio::test]
async fn setup_wizard_runs_once_and_replaces_defaults() {
    let app =
        rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), test_settings_pending_setup())
            .await
            .unwrap();
    let (_, status) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(status["data"]["required"], true);
    // Default accounts must not work before the wizard finishes (setup token would be pointless).
    for (user, pass) in [("admin", "123456"), ("demo", "123456")] {
        let (status, body) =
            call(&app, Method::POST, "/api/auth/login", None, Some(json!({"username": user, "password": pass}))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{user} {body}");
    }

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

/// Keeping the demo account means giving it a new password: the seeded `123456` is public.
#[tokio::test]
async fn setup_keeps_demo_only_with_a_new_password() {
    let app =
        rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), test_settings_pending_setup())
            .await
            .unwrap();
    let req = |demo: Option<&str>| {
        json!({"site_name": "Acme", "username": "root", "nickname": "", "password": "correct horse",
               "keep_demo": true, "demo_password": demo})
    };
    for (demo, why) in [
        (None, "missing"),
        (Some(""), "empty"),
        (Some("123456"), "too short"),
        (Some("1234567"), "7 chars"),
        (Some("demo"), "the username"),
        (Some("correct horse"), "the admin's"),
    ] {
        let (status, body) = call(&app, Method::POST, "/api/setup", None, Some(req(demo))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{why}: {body}");
    }
    let (_, pending) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(pending["data"]["required"], true, "a refused request changes nothing");
    let (status, body) = call(&app, Method::POST, "/api/setup", None, Some(req(Some("密码密码密码密码")))).await;
    assert_eq!(status, StatusCode::OK, "eight characters, whatever their bytes: {body}");
    let login = |p: &'static str| json!({"username": "demo", "password": p});
    let (status, _) = call(&app, Method::POST, "/api/auth/login", None, Some(login("123456"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the seeded demo password is gone");
    let (status, body) = call(&app, Method::POST, "/api/auth/login", None, Some(login("密码密码密码密码"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn setup_token_is_required_when_configured() {
    let settings =
        rusteck_server::Settings { setup_token: Some("s3t-up-t0ken".into()), ..test_settings_pending_setup() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let (_, status) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_eq!(status["data"]["token_required"], true);
    let req = |token: &str| {
        json!({"site_name": "Acme", "username": "root", "nickname": "", "password": "correct horse",
               "keep_demo": true, "demo_password": "demo pass 2", "token": token})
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
        ..test_settings()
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
        let settings = rusteck_server::Settings { redis_url: Some(redis_url.clone()), ..test_settings() };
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
