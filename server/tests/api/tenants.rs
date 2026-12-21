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
