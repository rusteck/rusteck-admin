//! Configuration bundles beyond the round trip in `system::config_bundles_carry_menus_dicts_and_params`:
//! choosing parts, updates, entries that can't be placed, and what must never travel.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};

use crate::common::*;

async fn export(app: &Router, token: &str, query: &str) -> Value {
    let (status, body) = call(app, Method::GET, &format!("/api/system/bundle{query}"), Some(token), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn import(app: &Router, token: &str, bundle: Value) -> (StatusCode, Value) {
    call(app, Method::POST, "/api/system/bundle", Some(token), Some(bundle)).await
}

fn bundle(parts: Value) -> Value {
    let mut b = json!({"format": "rusteck-bundle", "version": 1, "exported_at": ""});
    b.as_object_mut().unwrap().extend(parts.as_object().unwrap().clone());
    b
}

fn param(key: &str, value: &str) -> Value {
    json!({"key": key, "name": key, "value": value, "description": null, "public": false})
}

#[tokio::test]
async fn export_takes_only_the_parts_asked_for() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let only = export(&app, &admin, "?parts=dicts").await;
    assert!(only["dicts"].is_array());
    assert!(only.get("menus").is_none() && only.get("params").is_none(), "{only}");
    let two = export(&app, &admin, "?parts=menus,%20params").await;
    assert!(two["menus"].is_array() && two["params"].is_array() && two.get("dicts").is_none());
    let none = export(&app, &admin, "?parts=users").await;
    assert_eq!(none["format"], "rusteck-bundle");
    assert!(none.get("menus").is_none() && none.get("dicts").is_none() && none.get("params").is_none());

    // Parents always come before their children, so an import can link as it goes.
    let all = export(&app, &admin, "").await;
    let menus = all["menus"].as_array().unwrap();
    assert!(!menus.is_empty());
    let mut seen = std::collections::HashSet::from([String::new()]);
    for m in menus {
        assert!(seen.contains(m["parent"].as_str().unwrap()), "{m} comes before its parent");
        seen.insert(m["key"].as_str().unwrap().to_owned());
    }
    // An installation's own state is not configuration.
    let keys: Vec<&str> = all["params"].as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap()).collect();
    assert!(!keys.contains(&"system.initialized"), "{keys:?}");

    let demo = login(&app, "demo").await;
    let (status, _) = call(&app, Method::GET, "/api/system/bundle", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn import_updates_merges_and_never_deletes() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let before = export(&app, &admin, "").await;
    let dicts_before = before["dicts"].as_array().unwrap().len();
    assert!(dicts_before > 0, "seeded dictionaries");
    let mut dict = before["dicts"][0].clone();
    let code = dict["code"].as_str().unwrap().to_owned();

    // One changed name, one changed item, one new item; other dicts are not in the bundle at all.
    dict["name"] = json!("Renamed");
    dict["items"][0]["label"] = json!("Changed label");
    let kept_items = dict["items"].as_array().unwrap().len();
    dict["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"label": "New", "value": "zz-new", "color": null, "sort": 99, "enabled": true}));
    let (status, report) =
        import(&app, &admin, bundle(json!({"dicts": [dict], "params": [param("ui.motto", "one")]}))).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let r = &report["data"];
    assert_eq!((r["dicts"]["updated"].as_u64(), r["dicts"]["created"].as_u64()), (Some(1), Some(0)), "{r}");
    assert_eq!(
        (
            r["dict_items"]["updated"].as_u64(),
            r["dict_items"]["created"].as_u64(),
            r["dict_items"]["unchanged"].as_u64()
        ),
        (Some(1), Some(1), Some(kept_items as u64 - 1)),
        "{r}"
    );
    assert_eq!(r["params"]["created"], 1);
    assert_eq!(r["dry_run"], false);

    let after = export(&app, &admin, "").await;
    assert_eq!(after["dicts"].as_array().unwrap().len(), dicts_before, "nothing deleted");
    let got = after["dicts"].as_array().unwrap().iter().find(|d| d["code"] == code.as_str()).unwrap();
    assert_eq!(got["name"], "Renamed");
    assert_eq!(got["items"].as_array().unwrap().len(), kept_items + 1);

    // Updating a parameter, then an empty bundle: both leave everything else alone.
    let (_, report) = import(&app, &admin, bundle(json!({"params": [param("ui.motto", "two")]}))).await;
    assert_eq!(report["data"]["params"]["updated"], 1, "{report}");
    let (_, report) = import(&app, &admin, bundle(json!({"menus": [], "dicts": [], "params": []}))).await;
    assert_eq!(report["data"]["params"], json!({"created": 0, "updated": 0, "unchanged": 0, "skipped": 0}));
    let last = export(&app, &admin, "").await;
    assert_eq!(last["menus"], after["menus"]);
    let motto = last["params"].as_array().unwrap().iter().find(|p| p["key"] == "ui.motto").unwrap();
    assert_eq!(motto["value"], "two");
}

#[tokio::test]
async fn menus_without_a_parent_are_skipped() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let entry = |key: &str, parent: &str, title: &str, path: &str| {
        json!({"key": key, "parent": parent, "title": title, "path": path, "component": null, "icon": null,
            "sort": 1, "hidden": false, "permission": null, "link": null, "query": null})
    };
    let menus = json!([
        entry("path:/reports", "", "Reports", "/reports"),
        entry("path:/reports/daily", "path:/reports", "Daily", "/reports/daily"),
        entry("path:/orphan", "path:/nowhere", "Orphan", "/orphan"),
    ]);
    let (status, report) = import(&app, &admin, bundle(json!({"menus": menus}))).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["data"]["menus"], json!({"created": 2, "updated": 0, "unchanged": 0, "skipped": 1}));
    let all = export(&app, &admin, "?parts=menus").await;
    let paths: Vec<&str> = all["menus"].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap()).collect();
    assert!(paths.contains(&"/reports/daily") && !paths.contains(&"/orphan"), "{paths:?}");
    let daily = all["menus"].as_array().unwrap().iter().find(|m| m["path"] == "/reports/daily").unwrap();
    assert_eq!(daily["parent"], "path:/reports", "linked under the entry created just before");
}

#[tokio::test]
async fn bad_files_and_local_state_are_refused() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    for bad in [
        json!({"format": "rusteck-bundle", "version": 2, "exported_at": ""}),
        json!({"format": "something-else", "version": 1}),
    ] {
        let (status, _) = import(&app, &admin, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = import(&app, &admin, json!({"menus": []})).await;
    assert!(status.is_client_error(), "no format at all: {status}");

    // A bundle can't send the installation back to first-run setup.
    let (status, report) =
        import(&app, &admin, bundle(json!({"params": [param("system.initialized", "false")]}))).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["data"]["params"]["skipped"], 1);
    let (_, setup) = call(&app, Method::GET, "/api/setup", None, None).await;
    assert_ne!(setup["data"]["required"], true, "{setup}");
    login(&app, "admin").await;

    // A dry run reports and rolls back, even for new entries.
    let (_, dry) = call(
        &app,
        Method::POST,
        "/api/system/bundle?dry_run=true",
        Some(&admin),
        Some(bundle(json!({"params": [param("ui.dry", "x")]}))),
    )
    .await;
    assert_eq!((dry["data"]["dry_run"].as_bool(), dry["data"]["params"]["created"].as_u64()), (Some(true), Some(1)));
    let all = export(&app, &admin, "?parts=params").await;
    assert!(all["params"].as_array().unwrap().iter().all(|p| p["key"] != "ui.dry"));
}

/// System Settings are saved as the `system.config` parameter, so a bundle carries them. Imported
/// settings must take effect like settings saved on the page, not only after a restart.
#[tokio::test]
async fn imported_system_settings_apply_at_once() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, cfg) = call(&app, Method::GET, "/api/system/config", Some(&admin), None).await;
    let mut cfg = cfg["data"].clone();
    cfg["max_login_failures"] = json!(7);
    cfg["session_hours"] = json!(3);
    let (status, report) =
        import(&app, &admin, bundle(json!({"params": [param("system.config", &cfg.to_string())]}))).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let (_, now) = call(&app, Method::GET, "/api/system/config", Some(&admin), None).await;
    assert_eq!(now["data"], cfg);

    // Settings that the page would refuse are not saved from a bundle either.
    let mut bad = cfg.clone();
    bad["session_hours"] = json!(0);
    let (status, _) = import(&app, &admin, bundle(json!({"params": [param("system.config", &bad.to_string())]}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, now) = call(&app, Method::GET, "/api/system/config", Some(&admin), None).await;
    assert_eq!(now["data"], cfg, "unchanged");
}
