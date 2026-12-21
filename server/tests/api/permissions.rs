//! Roles, menus, API grants and data scope.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use rusteck_server::{auth::Jwt, build_app_with};
use serde_json::{Value, json};

use crate::common::*;

#[tokio::test]
async fn admin_sees_everything_demo_only_basic_menus() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;

    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert_eq!(me["data"]["is_admin"], true);

    let (_, menus) = call(&app, Method::GET, "/api/auth/menus", Some(&demo), None).await;
    let titles: Vec<&str> = menus["data"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Dashboard", "Profile"]);

    let (status, _) = call(&app, Method::GET, "/api/users", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn granting_an_api_opens_exactly_that_route() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;

    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let user_role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let list_users = apis["data"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["path"] == "/api/users" && a["method"] == "GET")
        .unwrap()["id"]
        .clone();

    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/api/roles/{user_role}/apis"),
        Some(&admin),
        Some(json!({"ids": [list_users]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::OK);
    // Same path, other method: still refused (matched by route template + method).
    let (status, _) = call(&app, Method::DELETE, "/api/users/1", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn guards_on_users_roles_and_menus() {
    let app = app().await;
    let admin = login(&app, "admin").await;

    let (status, _) = call(&app, Method::DELETE, "/api/users/1", Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "cannot delete yourself");

    let new_user = json!({"username": "tom", "password": "12345678", "nickname": ""});
    let (status, _) = call(&app, Method::POST, "/api/users", Some(&admin), Some(new_user.clone())).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::POST, "/api/users", Some(&admin), Some(new_user)).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let admin_role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "admin").unwrap()["id"].clone();
    let (status, _) = call(&app, Method::DELETE, &format!("/api/roles/{admin_role}"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "admin role is protected");

    // Moving "System" under its own child would create a cycle.
    let (_, tree) = call(&app, Method::GET, "/api/menus", Some(&admin), None).await;
    let system = tree["data"].as_array().unwrap().iter().find(|m| m["path"] == "/system").unwrap().clone();
    let child = system["children"][0]["id"].clone();
    let body = json!({"parent_id": child, "title": "System", "path": "/system", "sort": 10, "hidden": false});
    let (status, _) = call(&app, Method::PUT, &format!("/api/menus/{}", system["id"]), Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn button_permissions_follow_role_grants() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert!(me["data"]["permissions"].as_array().unwrap().iter().any(|p| p == "system:user:create"));

    let demo = login(&app, "demo").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;
    assert_eq!(me["data"]["permissions"], json!([]));

    // Find the "create user" button and grant it (plus the basic menus) to the user role.
    let (_, tree) = call(&app, Method::GET, "/api/menus", Some(&admin), None).await;
    fn walk(nodes: &Value, out: &mut Vec<Value>) {
        for n in nodes.as_array().unwrap() {
            out.push(n.clone());
            walk(&n["children"], out);
        }
    }
    let mut all = Vec::new();
    walk(&tree["data"], &mut all);
    let button = all.iter().find(|m| m["permission"] == "system:user:create").unwrap()["id"].clone();
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    let (_, current) = call(&app, Method::GET, &format!("/api/roles/{role}/menus"), Some(&admin), None).await;
    let mut ids: Vec<Value> = current["data"].as_array().unwrap().clone();
    ids.push(button);
    let (status, _) =
        call(&app, Method::PUT, &format!("/api/roles/{role}/menus"), Some(&admin), Some(json!({"ids": ids}))).await;
    assert_eq!(status, StatusCode::OK);

    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;
    assert_eq!(me["data"]["permissions"], json!(["system:user:create"]));
    // Buttons never show up as navigation.
    let (_, menus) = call(&app, Method::GET, "/api/auth/menus", Some(&demo), None).await;
    let mut nav = Vec::new();
    walk(&menus["data"], &mut nav);
    assert!(nav.iter().all(|m| m["permission"].is_null()));
}

#[tokio::test]
async fn buttons_need_a_parent_and_unique_code() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = |parent: i64| json!({"parent_id": parent, "title": "Print", "path": "", "sort": 1, "hidden": false, "permission": "system:user:print"});
    let (status, _) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(body(0))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(body(3))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(body(3))).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn permission_changes_apply_immediately_despite_cache() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let id = apis["data"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["path"] == "/api/users" && a["method"] == "GET")
        .unwrap()["id"]
        .clone();
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    call(&app, Method::PUT, &format!("/api/roles/{role}/apis"), Some(&admin), Some(json!({"ids": [id]}))).await;
    let (status, _) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn data_scope_limits_lists_and_writes() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let user_role = role_id(&app, &admin, "user").await;
    let list = api_id(&app, &admin, "GET", "/api/users").await;
    let reset = api_id(&app, &admin, "PUT", "/api/users/{id}/password").await;
    call(&app, Method::PUT, &format!("/api/roles/{user_role}/apis"), Some(&admin), Some(json!({"ids": [list, reset]})))
        .await;
    let demo = login(&app, "demo").await;
    let (_, all) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert!(all["data"]["total"].as_u64().unwrap() >= 2, "scope all sees everyone");

    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/api/roles/{user_role}/data-scope"),
        Some(&admin),
        Some(json!({"scope": "self"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, own) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    assert_eq!(own["data"]["total"], 1);
    assert_eq!(own["data"]["list"][0]["username"], "demo");
    let (status, _) =
        call(&app, Method::PUT, "/api/users/1/password", Some(&demo), Some(json!({"password": "hijacked"}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "writes outside the scope are refused");

    // `roles`: users holding the chosen roles, plus oneself.
    let admin_role = role_id(&app, &admin, "admin").await;
    let body = json!({"scope": "roles", "role_ids": [admin_role]});
    call(&app, Method::PUT, &format!("/api/roles/{user_role}/data-scope"), Some(&admin), Some(body)).await;
    let (_, scoped) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    let names: Vec<&str> =
        scoped["data"]["list"].as_array().unwrap().iter().map(|u| u["username"].as_str().unwrap()).collect();
    assert_eq!(names, ["admin", "demo"]);
}

#[tokio::test]
async fn switching_roles_narrows_permissions() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let user_role = role_id(&app, &admin, "user").await;
    let admin_role = role_id(&app, &admin, "admin").await;
    // Give admin the plain user role too.
    let body =
        json!({"username": "admin", "nickname": "Administrator", "enabled": true, "role_ids": [admin_role, user_role]});
    let (status, b) = call(&app, Method::PUT, "/api/users/1", Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{b}");

    let (status, _) = call(&app, Method::PUT, "/api/auth/role", Some(&admin), Some(json!({"role_id": 999}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    call(&app, Method::PUT, "/api/auth/role", Some(&admin), Some(json!({"role_id": user_role}))).await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&admin), None).await;
    assert_eq!((me["data"]["is_admin"].as_bool(), me["data"]["active_role_id"].clone()), (Some(false), user_role));
    let (status, _) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "acting as a plain user");

    call(&app, Method::PUT, "/api/auth/role", Some(&admin), Some(json!({"role_id": null}))).await;
    let (status, _) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn menu_links_are_validated() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let base = json!({"parent_id": 0, "title": "Docs", "path": "/docs", "sort": 1, "hidden": false});
    let with = |extra: Value| {
        let mut m = base.clone();
        m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        m
    };
    let (status, _) =
        call(&app, Method::POST, "/api/menus", Some(&admin), Some(with(json!({"link": "javascript:alert(1)"})))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) =
        call(&app, Method::POST, "/api/menus", Some(&admin), Some(with(json!({"link": "//evil.example"})))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let menu = with(json!({"link": "https://example.com", "embed": true, "component": "dashboard", "query": "?a=1"}));
    let (status, body) = call(&app, Method::POST, "/api/menus", Some(&admin), Some(menu)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, menus) = call(&app, Method::GET, "/api/auth/menus", Some(&admin), None).await;
    let docs = menus["data"].as_array().unwrap().iter().find(|m| m["path"] == "/docs").unwrap();
    assert_eq!(
        (docs["component"].clone(), docs["embed"].clone(), docs["query"].clone()),
        (Value::Null, json!(true), json!("a=1"))
    );
    // Seeded examples of both link kinds.
    let dev = menus["data"].as_array().unwrap().iter().find(|m| m["path"] == "/dev").unwrap();
    assert!(dev["children"].as_array().unwrap().iter().any(|m| m["path"] == "/system/api-docs" && m["embed"] == true));
}

#[tokio::test]
async fn upgrades_grant_new_file_apis_to_roles_that_manage_files() {
    use sea_orm::ConnectionTrait;
    let db = test_db().await;
    let app = build_app_with(db.clone(), Jwt::new("test-secret", 1), test_settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let user_role = roles["data"].as_array().unwrap().iter().find(|r| r["code"] == "user").unwrap()["id"].clone();
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let id = |method: &str, path: &str| {
        apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == path && a["method"] == method).unwrap()
            ["id"]
            .clone()
    };
    let set = |ids: Value| {
        let app = app.clone();
        let admin = admin.clone();
        let user_role = user_role.clone();
        async move {
            let (status, _) = call(
                &app,
                Method::PUT,
                &format!("/api/roles/{user_role}/apis"),
                Some(&admin),
                Some(json!({ "ids": ids })),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }
    };
    // A role from before media categories: it can list and rename files, nothing more.
    set(json!([id("GET", "/api/files"), id("PUT", "/api/files/{id}")])).await;
    db.execute_unprepared("DELETE FROM sys_seed_history WHERE name = 'grant:file_categories'").await.unwrap();

    let upgraded = build_app_with(db.clone(), Jwt::new("test-secret", 1), test_settings()).await.unwrap();
    let demo = login(&upgraded, "demo").await;
    let (status, _) = call(&upgraded, Method::GET, "/api/file-categories", Some(&demo), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) =
        call(&upgraded, Method::POST, "/api/file-categories", Some(&demo), Some(json!({"name": "Banners"}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, granted) = call(&upgraded, Method::GET, &format!("/api/roles/{user_role}/apis"), Some(&admin), None).await;
    assert_eq!(granted["data"].as_array().unwrap().len(), 7, "{granted}");
    let (status, _) = call(&upgraded, Method::DELETE, "/api/files", Some(&demo), Some(json!({"ids": []}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "deleting files was never granted");

    // Runs once: a revocation survives the next restart.
    set(json!([id("GET", "/api/files")])).await;
    let again = build_app_with(db, Jwt::new("test-secret", 1), test_settings()).await.unwrap();
    let (status, _) = call(&again, Method::GET, "/api/file-categories", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn dept_tree_data_scope_limits_users() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let user_role = role_id(&app, &admin, "user").await;
    let list = api_id(&app, &admin, "GET", "/api/users").await;
    call(&app, Method::PUT, &format!("/api/roles/{user_role}/apis"), Some(&admin), Some(json!({"ids": [list]}))).await;

    let dept_body =
        |name: &str, parent: Option<i64>| json!({"name": name, "parent_id": parent, "sort": 0, "enabled": true});
    let (status, hq) = call(&app, Method::POST, "/api/departments", Some(&admin), Some(dept_body("HQ", None))).await;
    assert_eq!(status, StatusCode::OK, "{hq}");
    let hq_id = hq["data"].as_i64().unwrap();
    let (_, eng) =
        call(&app, Method::POST, "/api/departments", Some(&admin), Some(dept_body("Engineering", Some(hq_id)))).await;
    let eng_id = eng["data"].as_i64().unwrap();

    let user_body = |username: &str, dept: i64| json!({"username": username, "password": "12345678", "nickname": username, "dept_id": dept, "role_ids": []});
    call(&app, Method::POST, "/api/users", Some(&admin), Some(user_body("hq_mgr", hq_id))).await;
    call(&app, Method::POST, "/api/users", Some(&admin), Some(user_body("eng_staff", eng_id))).await;

    let (_, all) = call(&app, Method::GET, "/api/users", Some(&admin), None).await;
    let demo_id = all["data"]["list"].as_array().unwrap().iter().find(|u| u["username"] == "demo").unwrap()["id"]
        .as_i64()
        .unwrap();
    let user_role_id = user_role.as_i64().unwrap();
    let demo_update = json!({"nickname": "Demo User", "email": null, "phone": null, "enabled": true, "role_ids": [user_role_id], "dept_id": eng_id, "position_id": null});
    call(&app, Method::PUT, &format!("/api/users/{demo_id}"), Some(&admin), Some(demo_update)).await;

    call(
        &app,
        Method::PUT,
        &format!("/api/roles/{user_role}/data-scope"),
        Some(&admin),
        Some(json!({"scope": "dept", "role_ids": []})),
    )
    .await;
    let demo = login(&app, "demo").await;
    let (_, scoped) = call(&app, Method::GET, "/api/users", Some(&demo), None).await;
    let names: Vec<&str> =
        scoped["data"]["list"].as_array().unwrap().iter().map(|u| u["username"].as_str().unwrap()).collect();
    assert_eq!(names, ["demo", "eng_staff"]);

    call(
        &app,
        Method::PUT,
        &format!("/api/roles/{user_role}/data-scope"),
        Some(&admin),
        Some(json!({"scope": "dept_and_below", "role_ids": []})),
    )
    .await;
    let (_, all2) = call(&app, Method::GET, "/api/users", Some(&admin), None).await;
    let hq_mgr_id = all2["data"]["list"].as_array().unwrap().iter().find(|u| u["username"] == "hq_mgr").unwrap()["id"]
        .as_i64()
        .unwrap();
    let hq_update = json!({"nickname": "HQ Mgr", "email": null, "phone": null, "enabled": true, "role_ids": [user_role_id], "dept_id": hq_id, "position_id": null});
    call(&app, Method::PUT, &format!("/api/users/{hq_mgr_id}"), Some(&admin), Some(hq_update)).await;
    let hq_mgr = login(&app, "hq_mgr").await;
    let (_, tree_scope) = call(&app, Method::GET, "/api/users", Some(&hq_mgr), None).await;
    let tree_names: BTreeSet<&str> =
        tree_scope["data"]["list"].as_array().unwrap().iter().map(|u| u["username"].as_str().unwrap()).collect();
    assert_eq!(tree_names, BTreeSet::from(["demo", "eng_staff", "hq_mgr"]));
}

#[tokio::test]
async fn system_pages_are_grouped_in_the_menu() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, tree) = call(&app, Method::GET, "/api/auth/menus", Some(&admin), None).await;
    let top: Vec<String> =
        tree["data"].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap().to_owned()).collect();
    for group in ["/access", "/org", "/system", "/ops", "/dev"] {
        assert!(top.contains(&group.to_owned()), "{group} in {top:?}");
    }
    let org = tree["data"].as_array().unwrap().iter().find(|m| m["path"] == "/org").unwrap();
    assert!(org["children"].as_array().unwrap().iter().any(|m| m["path"] == "/system/users"));
    // A role keeps the pages it had, now inside their groups.
    let demo = login(&app, "demo").await;
    let (_, tree) = call(&app, Method::GET, "/api/auth/menus", Some(&demo), None).await;
    let top: Vec<&str> = tree["data"].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap()).collect();
    assert!(!top.contains(&"/dev"), "{top:?}");
}

/// Only writes the auth and permission caches depend on drop cached entries, and only the entries
/// they touch. A user disabled behind the API's back stays signed in (cached) until a write that
/// concerns them; notifications, profiles, menus or other users' changes leave the entry alone.
#[tokio::test]
async fn writes_drop_only_the_cache_entries_they_touch() {
    use sea_orm::ConnectionTrait;
    let db = test_db().await;
    let app = build_app_with(db.clone(), Jwt::new("test-secret", 1), test_settings()).await.unwrap();
    let admin = login(&app, "admin").await;
    let user_role = role_id(&app, &admin, "user").await;
    let tom = json!({"username": "tom", "password": "12345678", "nickname": "Tom"});
    let (_, created) = call(&app, Method::POST, "/api/users", Some(&admin), Some(tom)).await;
    let tom = created["data"].as_i64().unwrap();
    let (_, created) =
        call(&app, Method::POST, "/api/roles", Some(&admin), Some(json!({"name": "Temp", "code": "temp"}))).await;
    let temp_role = created["data"].as_i64().unwrap();

    let demo = login(&app, "demo").await;
    let me = |token: String| {
        let app = app.clone();
        async move { call(&app, Method::GET, "/api/auth/me", Some(&token), None).await.0 }
    };
    assert_eq!(me(demo.clone()).await, StatusCode::OK, "cached now");
    db.execute_unprepared("UPDATE sys_users SET enabled = false WHERE username = 'demo'").await.unwrap();

    let unrelated = [
        (Method::PUT, "/api/notifications/read".to_owned(), json!({})),
        (Method::PUT, "/api/auth/profile".to_owned(), json!({"nickname": "Administrator"})),
        (
            Method::POST,
            "/api/menus".to_owned(),
            json!({"parent_id": 0, "title": "Extra", "path": "/extra", "sort": 99, "hidden": false}),
        ),
        (
            Method::PUT,
            format!("/api/users/{tom}"),
            json!({"username": "tom", "nickname": "Tommy", "enabled": true, "role_ids": []}),
        ),
        (Method::PUT, format!("/api/roles/{temp_role}/apis"), json!({"ids": []})),
    ];
    for (method, uri, body) in unrelated {
        let (status, res) = call(&app, method, &uri, Some(&admin), Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {res}");
        assert_eq!(me(demo.clone()).await, StatusCode::OK, "{uri} left demo's cached entry alone");
    }
    // Demo's own session write is no reason either.
    let (status, _) = call(&app, Method::PUT, "/api/notifications/read", Some(&demo), Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);

    // A change to a role demo holds reloads demo, and sees the account is disabled.
    let (status, _) =
        call(&app, Method::PUT, &format!("/api/roles/{user_role}/apis"), Some(&admin), Some(json!({"ids": []}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me(demo).await, StatusCode::FORBIDDEN);
}

/// Taking a permission away applies on the next request, however it is taken away.
#[tokio::test]
async fn revoked_permissions_apply_immediately() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let user_role = role_id(&app, &admin, "user").await;
    let list = api_id(&app, &admin, "GET", "/api/users").await;
    let demo = login(&app, "demo").await;
    let grant = |ids: Value| {
        let (app, admin, role) = (app.clone(), admin.clone(), user_role.clone());
        async move {
            let uri = format!("/api/roles/{role}/apis");
            assert_eq!(call(&app, Method::PUT, &uri, Some(&admin), Some(json!({"ids": ids}))).await.0, StatusCode::OK);
        }
    };
    let can_list = || {
        let (app, demo) = (app.clone(), demo.clone());
        async move { call(&app, Method::GET, "/api/users", Some(&demo), None).await.0 == StatusCode::OK }
    };

    grant(json!([list])).await;
    assert!(can_list().await);
    grant(json!([])).await;
    assert!(!can_list().await, "grant withdrawn");

    grant(json!([list])).await;
    assert!(can_list().await);
    let (_, users) = call(&app, Method::GET, "/api/users?keyword=demo", Some(&admin), None).await;
    let demo_id = users["data"]["list"][0]["id"].clone();
    let body = json!({"username": "demo", "nickname": "Demo", "enabled": true, "role_ids": []});
    assert_eq!(
        call(&app, Method::PUT, &format!("/api/users/{demo_id}"), Some(&admin), Some(body)).await.0,
        StatusCode::OK
    );
    assert!(!can_list().await, "role taken from the user");

    let body = json!({"username": "demo", "nickname": "Demo", "enabled": true, "role_ids": [user_role]});
    call(&app, Method::PUT, &format!("/api/users/{demo_id}"), Some(&admin), Some(body)).await;
    assert!(can_list().await);
    let (status, _) = call(&app, Method::DELETE, &format!("/api/roles/{user_role}"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!can_list().await, "role deleted");
}
