//! Multi-tenancy.

use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn tenants_are_kept_apart() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = json!({"code": "acme", "name": "Acme", "admin_username": "acme_admin", "admin_password": "12345678", "max_users": 2});
    let (code, res) = call(&app, Method::POST, "/api/tenants", Some(&admin), Some(body)).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    let tenant = res["data"].as_i64().unwrap();
    let acme = login(&app, "acme_admin").await;

    // Its admin sees only its own tenant…
    let (_, users) = call(&app, Method::GET, "/api/users", Some(&acme), None).await;
    assert_eq!(users["data"]["total"], 1, "{users}");
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&acme), None).await;
    let roles = roles["data"].as_array().unwrap().clone();
    assert_eq!(roles.len(), 1);
    let acme_role = roles[0]["id"].as_i64().unwrap();
    // …and can't run the installation, whatever its role holds.
    assert_eq!(call(&app, Method::GET, "/api/tenants", Some(&acme), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, Method::GET, "/api/codegen/info", Some(&acme), None).await.0, StatusCode::FORBIDDEN);
    let (code, _) = call(&app, Method::GET, "/api/dicts", Some(&acme), None).await;
    assert_ne!(code, StatusCode::FORBIDDEN, "dictionaries stay readable");

    // Users go into the tenant, with the tenant's roles only.
    let (_, platform_roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let demo_role = platform_roles["data"].as_array().unwrap().iter().find(|r| r["code"] != "admin").unwrap()["id"]
        .as_i64()
        .unwrap();
    let bob = json!({"username": "acme_bob", "password": "12345678", "nickname": "Bob", "role_ids": [demo_role]});
    assert_eq!(call(&app, Method::POST, "/api/users", Some(&acme), Some(bob)).await.0, StatusCode::BAD_REQUEST);
    let bob = json!({"username": "acme_bob", "password": "12345678", "nickname": "Bob", "role_ids": [acme_role]});
    let (code, res) = call(&app, Method::POST, "/api/users", Some(&acme), Some(bob)).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    let carol = json!({"username": "acme_carol", "password": "12345678", "nickname": "Carol"});
    assert_eq!(
        call(&app, Method::POST, "/api/users", Some(&acme), Some(carol)).await.0,
        StatusCode::BAD_REQUEST,
        "max 2 users"
    );
    let (_, all) = call(&app, Method::GET, "/api/users?page_size=100", Some(&admin), None).await;
    let admin_id = all["data"]["list"].as_array().unwrap().iter().find(|u| u["username"] == "admin").unwrap()["id"]
        .as_i64()
        .unwrap();
    let edit = json!({"nickname": "x", "enabled": true, "role_ids": []});
    assert_eq!(
        call(&app, Method::PUT, &format!("/api/users/{admin_id}"), Some(&acme), Some(edit)).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, Method::PUT, &format!("/api/roles/{demo_role}/menus"), Some(&acme), Some(json!({"ids": []})))
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // Roles can be given only what the tenant admin holds.
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=1000", Some(&admin), None).await;
    let tenants_api =
        apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == "/api/tenants").unwrap()["id"]
            .as_i64()
            .unwrap();
    let (code, res) =
        call(&app, Method::POST, "/api/roles", Some(&acme), Some(json!({"name": "Staff", "code": "acme_staff"}))).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    let staff = res["data"].as_i64().unwrap();
    let (code, _) =
        call(&app, Method::PUT, &format!("/api/roles/{staff}/apis"), Some(&acme), Some(json!({"ids": [tenants_api]})))
            .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // Forms: a tenant's form is for its own people.
    let form = json!({"key": "acme-survey", "name": "Survey", "schema": {"fields": [{"kind": "text", "name": "a", "label": "A"}]}});
    assert_eq!(call(&app, Method::POST, "/api/forms", Some(&acme), Some(form)).await.0, StatusCode::OK);
    let bob = login(&app, "acme_bob").await;
    assert_eq!(call(&app, Method::GET, "/api/forms/fill/acme-survey", Some(&bob), None).await.0, StatusCode::OK);
    let demo = login(&app, "demo").await;
    assert_eq!(
        call(&app, Method::GET, "/api/forms/fill/acme-survey", Some(&demo), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, forms) = call(&app, Method::GET, "/api/forms", Some(&admin), None).await;
    assert_eq!(forms["data"]["total"], 1, "the platform sees every tenant's forms");

    // Disabling the tenant shuts its users out at once; a tenant with users can't be deleted.
    let off = json!({"name": "Acme", "enabled": false});
    assert_eq!(
        call(&app, Method::PUT, &format!("/api/tenants/{tenant}"), Some(&admin), Some(off)).await.0,
        StatusCode::OK
    );
    assert_eq!(call(&app, Method::GET, "/api/users", Some(&acme), None).await.0, StatusCode::FORBIDDEN);
    let (code, _) = call(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"username": "acme_bob", "password": "12345678"})),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    assert_eq!(
        call(&app, Method::DELETE, &format!("/api/tenants/{tenant}"), Some(&admin), None).await.0,
        StatusCode::CONFLICT
    );

    // Export bundles tenant-scoped data without passwords.
    let (code, bundle) = call(&app, Method::GET, &format!("/api/tenants/{tenant}/export"), Some(&admin), None).await;
    assert_eq!(code, StatusCode::OK, "{bundle}");
    assert_eq!(bundle["tenant"]["code"], "acme");
    assert!(bundle["users"].as_array().is_some_and(|u| !u.is_empty()));
    assert!(bundle["users"][0].get("password").is_none());

    let on = json!({"name": "Acme", "enabled": true});
    call(&app, Method::PUT, &format!("/api/tenants/{tenant}"), Some(&admin), Some(on)).await;

    // Destroy removes the tenant and its people; needs the exact name.
    let (code, _) = call(
        &app,
        Method::POST,
        &format!("/api/tenants/{tenant}/destroy"),
        Some(&admin),
        Some(json!({"confirm": "wrong"})),
    )
    .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (code, _) = call(
        &app,
        Method::POST,
        &format!("/api/tenants/{tenant}/destroy"),
        Some(&admin),
        Some(json!({"confirm": "Acme"})),
    )
    .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(call(&app, Method::GET, "/api/tenants", Some(&admin), None).await.1["data"]["total"], 0);
    assert_ne!(
        call(
            &app,
            Method::POST,
            "/api/auth/login",
            None,
            Some(json!({"username": "acme_admin", "password": "12345678"}))
        )
        .await
        .0,
        StatusCode::OK
    );
}

async fn tenant_admin(app: &axum::Router, admin: &str, code: &str) -> String {
    let body =
        json!({"code": code, "name": code, "admin_username": format!("{code}_admin"), "admin_password": "12345678"});
    let (status, res) = call(app, Method::POST, "/api/tenants", Some(admin), Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    login(app, &format!("{code}_admin")).await
}

async fn create_role(app: &axum::Router, token: &str, code: &str) -> (StatusCode, serde_json::Value) {
    call(app, Method::POST, "/api/roles", Some(token), Some(json!({"name": code, "code": code}))).await
}

/// Role codes are unique within a tenant only, and a clash never reveals another tenant's roles.
#[tokio::test]
async fn role_codes_are_unique_per_tenant() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let acme = tenant_admin(&app, &admin, "acme").await;
    let globex = tenant_admin(&app, &admin, "globex").await;

    let (status, res) = create_role(&app, &acme, "finance").await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let acme_finance = res["data"].as_i64().unwrap();
    assert_eq!(create_role(&app, &globex, "finance").await.0, StatusCode::OK, "another tenant's code is free");
    assert_eq!(create_role(&app, &admin, "finance").await.0, StatusCode::OK, "so is the platform's");
    assert_eq!(create_role(&app, &acme, "user").await.0, StatusCode::OK, "the platform's `user` is no clash");

    let (status, res) = create_role(&app, &acme, "finance").await;
    assert_eq!((status, res["msg"].as_str()), (StatusCode::CONFLICT, Some("role code finance already exists")));
    let rename = json!({"name": "Finance", "code": "user"});
    let (status, _) = call(&app, Method::PUT, &format!("/api/roles/{acme_finance}"), Some(&acme), Some(rename)).await;
    assert_eq!(status, StatusCode::CONFLICT, "its own `user` role");
    let rename = json!({"name": "Finance", "code": "globex_admin"});
    let (status, res) = call(&app, Method::PUT, &format!("/api/roles/{acme_finance}"), Some(&acme), Some(rename)).await;
    assert_eq!(status, StatusCode::OK, "{res}");

    // A tenant code that ends up like another tenant's admin role code is fine too.
    let (_, created) = create_role(&app, &admin, "initech_admin").await;
    assert!(created["data"].is_i64());
    tenant_admin(&app, &admin, "initech").await;
}

/// Requests racing past the existence check meet the database's unique index: 409, not 500.
#[tokio::test]
async fn racing_duplicate_roles_conflict() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let results = futures::future::join_all((0..8).map(|_| create_role(&app, &admin, "race"))).await;
    let mut statuses: Vec<StatusCode> = results.into_iter().map(|(s, _)| s).collect();
    statuses.sort();
    assert_eq!(statuses[0], StatusCode::OK);
    assert!(statuses[1..].iter().all(|s| *s == StatusCode::CONFLICT), "{statuses:?}");
}

/// Whatever the database (Postgres 23505, MySQL 1062, SQLite 2067), a unique violation is a 409
/// whose message names neither the table nor the clashing value.
#[tokio::test]
async fn unique_violations_map_to_conflict() {
    use axum::response::IntoResponse;
    use http_body_util::BodyExt;
    use rusteck_server::{entity::role, error::AppError};
    use sea_orm::{ActiveModelTrait, Set};

    let db = test_db().await;
    let _ =
        rusteck_server::build_app_with(db.clone(), rusteck_server::auth::Jwt::new("test-secret", 1), test_settings())
            .await
            .unwrap();
    let row = |tenant_id: i64| role::ActiveModel {
        name: Set("Dup".into()),
        code: Set("user".into()),
        description: Set(None),
        data_scope: Set("all".into()),
        home_path: Set("/dashboard".into()),
        tenant_id: Set(tenant_id),
        created_at: Set(chrono::Utc::now().into()),
        updated_at: Set(chrono::Utc::now().into()),
        ..Default::default()
    };
    // The seeded platform role `user` again.
    let err = row(0).insert(&db).await.unwrap_err();
    let res = AppError::from(err).into_response();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let body = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(!body.contains("sys_roles") && !body.contains("user"), "{body}");
    // The same code in another tenant is allowed.
    row(42).insert(&db).await.unwrap();
}

/// An install from before per-tenant codes (a unique on `code` alone) is upgraded in place,
/// keeping every role and id.
#[tokio::test]
async fn upgrade_scopes_role_codes_to_the_tenant() {
    use sea_orm::{ConnectionTrait, DbBackend};
    let db = test_db().await;
    let jwt = || rusteck_server::auth::Jwt::new("test-secret", 1);
    let _ = rusteck_server::build_app_with(db.clone(), jwt(), test_settings()).await.unwrap();

    // Back to the old schema, as the entity used to create it.
    let index = rusteck_server::migration::ROLE_CODE_INDEX;
    match db.get_database_backend() {
        DbBackend::Postgres => {
            db.execute_unprepared(&format!("DROP INDEX \"{index}\"")).await.unwrap();
            db.execute_unprepared("ALTER TABLE sys_roles ADD CONSTRAINT sys_roles_code_key UNIQUE (code)")
                .await
                .unwrap();
        }
        DbBackend::MySql => {
            db.execute_unprepared(&format!(
                "ALTER TABLE sys_roles DROP INDEX `{index}`, ADD UNIQUE KEY `code` (`code`)"
            ))
            .await
            .unwrap();
        }
        _ => {
            let row = db
                .query_one_raw(sea_orm::Statement::from_string(
                    DbBackend::Sqlite,
                    "SELECT sql FROM sqlite_master WHERE name = 'sys_roles'",
                ))
                .await
                .unwrap()
                .unwrap();
            let ddl: String = row.try_get_by_index(0).unwrap();
            let old = ddl.replacen("\"code\" varchar NOT NULL", "\"code\" varchar NOT NULL UNIQUE", 1);
            assert_ne!(old, ddl, "{ddl}");
            db.execute_unprepared("ALTER TABLE sys_roles RENAME TO sys_roles_tmp").await.unwrap();
            db.execute_unprepared(&old).await.unwrap();
            db.execute_unprepared("INSERT INTO sys_roles SELECT * FROM sys_roles_tmp").await.unwrap();
            db.execute_unprepared("DROP TABLE sys_roles_tmp").await.unwrap();
        }
    }
    db.execute_unprepared("DELETE FROM seaql_migrations WHERE version = 'm20261225_000001_role_code_per_tenant'")
        .await
        .unwrap();

    let app = rusteck_server::build_app_with(db.clone(), jwt(), test_settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert_eq!(me["data"]["is_admin"], true, "roles and their ids survived");
    let acme = tenant_admin(&app, &admin, "acme").await;
    assert_eq!(create_role(&app, &acme, "user").await.0, StatusCode::OK, "codes are per tenant now");
    assert_eq!(create_role(&app, &acme, "user").await.0, StatusCode::CONFLICT);
    let manager = sea_orm_migration::SchemaManager::new(&db);
    assert!(manager.has_index("sys_roles", index).await.unwrap());
    assert!(manager.has_index("sys_roles", "idx-sys_roles-tenant_id").await.unwrap());
}
