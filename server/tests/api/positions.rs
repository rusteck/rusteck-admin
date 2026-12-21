//! Positions: CRUD, codes unique per tenant, users still assigned, and tenants kept apart.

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

    // Codes are unique per tenant (like role codes): another tenant's code is free, and a clash
    // within the tenant is a conflict that names only its own position.
    let (status, body) = create(&app, &acme, json!({"name": "Manager", "code": "mgr"})).await;
    assert_eq!(status, StatusCode::OK, "another tenant's code is free: {body}");
    let own = body["data"].as_i64().unwrap();
    let (status, body) = create(&app, &acme, json!({"name": "Manager", "code": "mgr"})).await;
    assert_eq!((status, body["msg"].as_str()), (StatusCode::CONFLICT, Some("position code mgr already exists")));
    let (status, body) = create(&app, &acme, json!({"name": "Lead", "code": "acme_lead"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let lead = body["data"].as_i64().unwrap();
    let seen: Vec<i64> = list(&app, &acme).await.iter().map(|p| p["id"].as_i64().unwrap()).collect();
    assert_eq!(seen, [own, lead], "only its own");
    assert!(list(&app, &admin).await.iter().any(|p| p["id"] == own), "the platform sees every tenant's");
    assert_eq!(
        create(&app, &admin, json!({"name": "Lead", "code": "acme_lead"})).await.0,
        StatusCode::OK,
        "nor is a tenant's code a clash for the platform"
    );

    let rename = |id: i64, code: &'static str| {
        let app = app.clone();
        let acme = acme.clone();
        async move {
            let body = json!({"name": "M", "code": code});
            call(&app, Method::PUT, &format!("/api/positions/{id}"), Some(&acme), Some(body)).await.0
        }
    };
    assert_eq!(rename(lead, "mgr").await, StatusCode::CONFLICT, "renaming onto its own other code");
    assert_eq!(rename(lead, "lead").await, StatusCode::OK, "a free code");

    // Another tenant's position is not there for it.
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

/// Requests racing past the existence check meet the database's unique index: 409, not 500.
#[tokio::test]
async fn racing_duplicate_positions_conflict() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = || json!({"name": "Race", "code": "race"});
    let results = futures::future::join_all((0..8).map(|_| create(&app, &admin, body()))).await;
    let mut statuses: Vec<StatusCode> = results.into_iter().map(|(s, _)| s).collect();
    statuses.sort();
    assert_eq!(statuses[0], StatusCode::OK);
    assert!(statuses[1..].iter().all(|s| *s == StatusCode::CONFLICT), "{statuses:?}");
}

/// An install from before per-tenant position codes (a unique on `code` alone) is upgraded in
/// place, keeping every position and id.
#[tokio::test]
async fn upgrade_scopes_position_codes_to_the_tenant() {
    use sea_orm::{ConnectionTrait, DbBackend};
    let db = test_db().await;
    let jwt = || rusteck_server::auth::Jwt::new("test-secret", 1);
    let app = rusteck_server::build_app_with(db.clone(), jwt(), test_settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, created) = create(&app, &admin, json!({"name": "Manager", "code": "mgr"})).await;
    let mgr = created["data"].as_i64().unwrap();

    // Back to the old schema, as the entity used to create it.
    let index = rusteck_server::migration::POSITION_CODE_INDEX;
    match db.get_database_backend() {
        DbBackend::Postgres => {
            db.execute_unprepared(&format!("DROP INDEX \"{index}\"")).await.unwrap();
            db.execute_unprepared("ALTER TABLE sys_positions ADD CONSTRAINT sys_positions_code_key UNIQUE (code)")
                .await
                .unwrap();
        }
        DbBackend::MySql => {
            db.execute_unprepared(&format!(
                "ALTER TABLE sys_positions DROP INDEX `{index}`, ADD UNIQUE KEY `code` (`code`)"
            ))
            .await
            .unwrap();
        }
        _ => {
            let row = db
                .query_one_raw(sea_orm::Statement::from_string(
                    DbBackend::Sqlite,
                    "SELECT sql FROM sqlite_master WHERE name = 'sys_positions'",
                ))
                .await
                .unwrap()
                .unwrap();
            let ddl: String = row.try_get_by_index(0).unwrap();
            let old = ddl.replacen("\"code\" varchar NOT NULL", "\"code\" varchar NOT NULL UNIQUE", 1);
            assert_ne!(old, ddl, "{ddl}");
            db.execute_unprepared("ALTER TABLE sys_positions RENAME TO sys_positions_tmp").await.unwrap();
            db.execute_unprepared(&old).await.unwrap();
            db.execute_unprepared("INSERT INTO sys_positions SELECT * FROM sys_positions_tmp").await.unwrap();
            db.execute_unprepared("DROP TABLE sys_positions_tmp").await.unwrap();
        }
    }
    db.execute_unprepared("DELETE FROM seaql_migrations WHERE version = 'm20261226_000001_position_code_per_tenant'")
        .await
        .unwrap();

    let app = rusteck_server::build_app_with(db.clone(), jwt(), test_settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    assert!(list(&app, &admin).await.iter().any(|p| p["id"] == mgr && p["code"] == "mgr"), "rows and ids survived");
    let tenant = json!({"code": "acme", "name": "Acme", "admin_username": "acme_admin", "admin_password": "12345678"});
    let (status, body) = call(&app, Method::POST, "/api/tenants", Some(&admin), Some(tenant)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let acme = login(&app, "acme_admin").await;
    let mgr = || json!({"name": "Manager", "code": "mgr"});
    assert_eq!(create(&app, &acme, mgr()).await.0, StatusCode::OK, "codes are per tenant now");
    assert_eq!(create(&app, &acme, mgr()).await.0, StatusCode::CONFLICT);
    let manager = sea_orm_migration::SchemaManager::new(&db);
    assert!(manager.has_index("sys_positions", index).await.unwrap());
    assert!(manager.has_index("sys_positions", "idx-sys_positions-tenant_id").await.unwrap());
}
