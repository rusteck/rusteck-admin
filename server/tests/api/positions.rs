//! Positions: CRUD, unique codes, users still assigned, and tenants kept apart.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};

use crate::common::*;

async fn list(app: &Router, token: &str) -> Vec<Value> {
    let (status, body) = call(app, Method::GET, "/api/positions", Some(token), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["data"].as_array().unwrap().clone()
}

async fn create(app: &Router, token: &str, body: Value) -> (StatusCode, Value) {
    call(app, Method::POST, "/api/positions", Some(token), Some(body)).await
}

#[tokio::test]
async fn positions_crud_with_unique_codes() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let seeded = list(&app, &admin).await.len();

    let (status, dev) = create(&app, &admin, json!({"name": "  Developer ", "code": " dev ", "sort": 2})).await;
    assert_eq!(status, StatusCode::OK, "{dev}");
    let dev = dev["data"].as_i64().unwrap();
    let (_, lead) = create(&app, &admin, json!({"name": "Lead", "code": "lead", "sort": 1, "enabled": false})).await;
    let lead = lead["data"].as_i64().unwrap();
    let all = list(&app, &admin).await;
    assert_eq!(all.len(), seeded + 2);
    let got = all.iter().find(|p| p["id"] == dev).unwrap();
    assert_eq!(
        (got["name"].as_str(), got["code"].as_str(), got["enabled"].as_bool()),
        (Some("Developer"), Some("dev"), Some(true))
    );
    let order: Vec<i64> =
        all.iter().filter(|p| p["id"] == dev || p["id"] == lead).map(|p| p["id"].as_i64().unwrap()).collect();
    assert_eq!(order, [lead, dev], "sorted by sort");

    for bad in [json!({"name": " ", "code": "x"}), json!({"name": "X", "code": ""})] {
        assert_eq!(create(&app, &admin, bad).await.0, StatusCode::BAD_REQUEST);
    }
    assert_eq!(create(&app, &admin, json!({"name": "Other", "code": "dev"})).await.0, StatusCode::CONFLICT);

    let put = |id: i64, body: Value| {
        let app = app.clone();
        let admin = admin.clone();
        async move { call(&app, Method::PUT, &format!("/api/positions/{id}"), Some(&admin), Some(body)).await.0 }
    };
    assert_eq!(
        put(dev, json!({"name": "Engineer", "code": "dev", "sort": 3})).await,
        StatusCode::OK,
        "own code is fine"
    );
    assert_eq!(put(dev, json!({"name": "Engineer", "code": "lead"})).await, StatusCode::CONFLICT);
    assert_eq!(put(dev, json!({"name": "", "code": "dev"})).await, StatusCode::BAD_REQUEST);
    assert_eq!(put(999_999, json!({"name": "X", "code": "x"})).await, StatusCode::NOT_FOUND);
    let got = list(&app, &admin).await.into_iter().find(|p| p["id"] == dev).unwrap();
    assert_eq!((got["name"].as_str(), got["sort"].as_i64()), (Some("Engineer"), Some(3)));

    // A position with users can't go; once they move, it can.
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "eve", "password": "12345678", "nickname": "Eve", "position_id": dev})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let eve = body["data"].as_i64().unwrap();
    let delete = |id: i64| {
        let app = app.clone();
        let admin = admin.clone();
        async move { call(&app, Method::DELETE, &format!("/api/positions/{id}"), Some(&admin), None).await }
    };
    let (status, body) = delete(dev).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let unassign = json!({"nickname": "Eve", "enabled": true, "role_ids": [], "position_id": null});
    let (status, body) = call(&app, Method::PUT, &format!("/api/users/{eve}"), Some(&admin), Some(unassign)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(delete(dev).await.0, StatusCode::OK);
    assert_eq!(delete(dev).await.0, StatusCode::NOT_FOUND);
    assert_eq!(list(&app, &admin).await.len(), seeded + 1);

    // Assigning a position that doesn't exist is refused.
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "eve2", "password": "12345678", "nickname": "Eve", "position_id": 999_999})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let demo = login(&app, "demo").await;
    assert_eq!(create(&app, &demo, json!({"name": "X", "code": "x"})).await.0, StatusCode::FORBIDDEN);
    let (status, _) = call(&app, Method::DELETE, &format!("/api/positions/{lead}"), Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn tenants_have_their_own_positions() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, platform) = create(&app, &admin, json!({"name": "Manager", "code": "mgr"})).await;
    let platform = platform["data"].as_i64().unwrap();
    let tenant = json!({"code": "acme", "name": "Acme", "admin_username": "acme_admin", "admin_password": "12345678"});
    let (status, body) = call(&app, Method::POST, "/api/tenants", Some(&admin), Some(tenant)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let acme = login(&app, "acme_admin").await;

    // Codes are unique across the installation (like role codes): a clash is a conflict, not a 500.
    let (status, body) = create(&app, &acme, json!({"name": "Manager", "code": "mgr"})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = create(&app, &acme, json!({"name": "Manager", "code": "acme_mgr"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let own = body["data"].as_i64().unwrap();
    let seen: Vec<i64> = list(&app, &acme).await.iter().map(|p| p["id"].as_i64().unwrap()).collect();
    assert_eq!(seen, [own], "only its own");
    assert!(list(&app, &admin).await.iter().any(|p| p["id"] == own), "the platform sees every tenant's");

    // Another tenant's position is not there for it.
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/api/positions/{own}"),
        Some(&acme),
        Some(json!({"name": "M", "code": "mgr"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "renaming onto another tenant's code");
    let edit = json!({"name": "Taken", "code": "taken"});
    let (status, _) = call(&app, Method::PUT, &format!("/api/positions/{platform}"), Some(&acme), Some(edit)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&app, Method::DELETE, &format!("/api/positions/{platform}"), Some(&acme), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&acme),
        Some(json!({"username": "acme_eve", "password": "12345678", "nickname": "Eve", "position_id": platform})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&acme),
        Some(json!({"username": "acme_eve", "password": "12345678", "nickname": "Eve", "position_id": own})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let platform_names: Vec<String> =
        list(&app, &admin).await.iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect();
    assert!(!platform_names.contains(&"Taken".to_owned()), "{platform_names:?}");
}
