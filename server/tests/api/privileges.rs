//! Platform users who aren't admins can't raise their own (or anyone's) privileges: they grant
//! and assign only what they hold, and only an admin hands out the admin role.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};

use crate::common::*;

const OPS_APIS: &[(&str, &str)] = &[
    ("GET", "/api/users"),
    ("POST", "/api/users"),
    ("PUT", "/api/users/{id}"),
    ("PUT", "/api/users/{id}/password"),
    ("GET", "/api/roles"),
    ("PUT", "/api/roles/{id}/menus"),
    ("PUT", "/api/roles/{id}/apis"),
];

/// A platform role "ops" that manages users and role grants (but holds nothing else), a user
/// "mallory" holding it, and the tokens of admin and mallory.
struct Setup {
    app: Router,
    admin: String,
    mallory: String,
    mallory_id: Value,
    ops: Value,
}

async fn setup() -> Setup {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (status, body) =
        call(&app, Method::POST, "/api/roles", Some(&admin), Some(json!({"name": "Ops", "code": "ops"}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ops = body["data"].clone();
    let mut apis = Vec::new();
    for (method, path) in OPS_APIS {
        apis.push(api_id(&app, &admin, method, path).await);
    }
    put(&app, &admin, &format!("/api/roles/{ops}/apis"), json!({"ids": apis}), StatusCode::OK).await;
    // Same menus as the basic "user" role, so mallory may hand that role out.
    let user_role = role_id(&app, &admin, "user").await;
    let (_, menus) = call(&app, Method::GET, &format!("/api/roles/{user_role}/menus"), Some(&admin), None).await;
    put(&app, &admin, &format!("/api/roles/{ops}/menus"), json!({"ids": menus["data"]}), StatusCode::OK).await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "mallory", "password": "12345678", "nickname": "", "role_ids": [ops]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mallory_id = body["data"].clone();
    let mallory = login(&app, "mallory").await;
    Setup { app, admin, mallory, mallory_id, ops }
}

async fn put(app: &Router, token: &str, uri: &str, body: Value, want: StatusCode) -> Value {
    let (status, res) = call(app, Method::PUT, uri, Some(token), Some(body)).await;
    assert_eq!(status, want, "PUT {uri}: {res}");
    res
}

fn user_body(role_ids: Value) -> Value {
    json!({"nickname": "x", "enabled": true, "role_ids": role_ids})
}

async fn all_ids(app: &Router, admin: &str) -> (Vec<Value>, Vec<Value>) {
    let (_, apis) = call(app, Method::GET, "/api/apis?page_size=500", Some(admin), None).await;
    let apis = apis["data"]["list"].as_array().unwrap().iter().map(|a| a["id"].clone()).collect();
    let (_, tree) = call(app, Method::GET, "/api/menus", Some(admin), None).await;
    fn walk(nodes: &Value, out: &mut Vec<Value>) {
        for n in nodes.as_array().into_iter().flatten() {
            out.push(n["id"].clone());
            walk(&n["children"], out);
        }
    }
    let mut menus = Vec::new();
    walk(&tree["data"], &mut menus);
    (menus, apis)
}

#[tokio::test]
async fn non_admin_cannot_give_themselves_the_admin_role() {
    let s = setup().await;
    let admin_role = role_id(&s.app, &s.admin, "admin").await;
    let uri = format!("/api/users/{}", s.mallory_id);
    put(&s.app, &s.mallory, &uri, user_body(json!([s.ops, admin_role])), StatusCode::FORBIDDEN).await;
    put(&s.app, &s.mallory, &uri, user_body(json!([admin_role])), StatusCode::FORBIDDEN).await;

    let mallory = login(&s.app, "mallory").await;
    let (_, me) = call(&s.app, Method::GET, "/api/auth/me", Some(&mallory), None).await;
    assert_eq!(me["data"]["is_admin"], false, "{me}");
    // Editing their own details, roles unchanged, still works.
    put(&s.app, &s.mallory, &uri, user_body(json!([s.ops])), StatusCode::OK).await;
}

#[tokio::test]
async fn non_admin_cannot_grant_their_role_more_than_it_holds() {
    let s = setup().await;
    let (menus, apis) = all_ids(&s.app, &s.admin).await;
    put(&s.app, &s.mallory, &format!("/api/roles/{}/apis", s.ops), json!({"ids": apis}), StatusCode::FORBIDDEN).await;
    put(&s.app, &s.mallory, &format!("/api/roles/{}/menus", s.ops), json!({"ids": menus}), StatusCode::FORBIDDEN).await;
    // Nor to any other role.
    let user_role = role_id(&s.app, &s.admin, "user").await;
    put(&s.app, &s.mallory, &format!("/api/roles/{user_role}/apis"), json!({"ids": apis}), StatusCode::FORBIDDEN).await;

    // Nothing changed: still refused a route ops never had.
    let (status, _) = call(&s.app, Method::DELETE, "/api/users/1", Some(&s.mallory), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Within what ops holds is fine.
    let list_users = api_id(&s.app, &s.admin, "GET", "/api/users").await;
    put(&s.app, &s.mallory, &format!("/api/roles/{user_role}/apis"), json!({"ids": [list_users]}), StatusCode::OK)
        .await;
}

#[tokio::test]
async fn non_admin_cannot_assign_roles_beyond_their_own() {
    let s = setup().await;
    // "auditor" may delete users, which ops can't.
    let (_, body) =
        call(&s.app, Method::POST, "/api/roles", Some(&s.admin), Some(json!({"name": "Auditor", "code": "auditor"})))
            .await;
    let auditor = body["data"].clone();
    let delete_user = api_id(&s.app, &s.admin, "DELETE", "/api/users/{id}").await;
    put(&s.app, &s.admin, &format!("/api/roles/{auditor}/apis"), json!({"ids": [delete_user]}), StatusCode::OK).await;

    let new_user =
        |name: &str, roles: Value| json!({"username": name, "password": "12345678", "nickname": "", "role_ids": roles});
    let (status, body) =
        call(&s.app, Method::POST, "/api/users", Some(&s.mallory), Some(new_user("eve", json!([auditor])))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let admin_role = role_id(&s.app, &s.admin, "admin").await;
    let (status, body) =
        call(&s.app, Method::POST, "/api/users", Some(&s.mallory), Some(new_user("eve", json!([admin_role])))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    // demo holds "user"; mallory may not add auditor nor admin to it.
    let (_, users) = call(&s.app, Method::GET, "/api/users?keyword=demo", Some(&s.admin), None).await;
    let demo = users["data"]["list"][0]["id"].clone();
    let user_role = role_id(&s.app, &s.admin, "user").await;
    let uri = format!("/api/users/{demo}");
    put(&s.app, &s.mallory, &uri, user_body(json!([user_role, auditor])), StatusCode::FORBIDDEN).await;
    put(&s.app, &s.mallory, &uri, user_body(json!([user_role, admin_role])), StatusCode::FORBIDDEN).await;

    // Nor take over the admin's account.
    put(&s.app, &s.mallory, "/api/users/1/password", json!({"password": "hijacked"}), StatusCode::FORBIDDEN).await;
    put(&s.app, &s.mallory, "/api/users/1", user_body(json!([admin_role])), StatusCode::FORBIDDEN).await;

    // A role within their own permissions is fine.
    let (status, body) =
        call(&s.app, Method::POST, "/api/users", Some(&s.mallory), Some(new_user("eve", json!([user_role])))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn admin_still_grants_and_assigns_anything() {
    let s = setup().await;
    let (menus, apis) = all_ids(&s.app, &s.admin).await;
    put(&s.app, &s.admin, &format!("/api/roles/{}/apis", s.ops), json!({"ids": apis}), StatusCode::OK).await;
    put(&s.app, &s.admin, &format!("/api/roles/{}/menus", s.ops), json!({"ids": menus}), StatusCode::OK).await;

    let admin_role = role_id(&s.app, &s.admin, "admin").await;
    put(
        &s.app,
        &s.admin,
        &format!("/api/users/{}", s.mallory_id),
        user_body(json!([s.ops, admin_role])),
        StatusCode::OK,
    )
    .await;
    let mallory = login(&s.app, "mallory").await;
    let (_, me) = call(&s.app, Method::GET, "/api/auth/me", Some(&mallory), None).await;
    assert_eq!(me["data"]["is_admin"], true, "{me}");

    let (status, body) = call(
        &s.app,
        Method::POST,
        "/api/users",
        Some(&s.admin),
        Some(json!({"username": "root2", "password": "12345678", "nickname": "", "role_ids": [admin_role]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// A platform user allowed to create tenants hands the new tenant's admin no more than they hold:
/// a template role beyond them is refused, the default package is cut down to their own grants.
#[tokio::test]
async fn non_admin_cannot_seed_a_tenant_with_more_than_they_hold() {
    let s = setup().await;
    let mut apis = Vec::new();
    for (method, path) in OPS_APIS.iter().chain(&[("POST", "/api/tenants")]) {
        apis.push(api_id(&s.app, &s.admin, method, path).await);
    }
    put(&s.app, &s.admin, &format!("/api/roles/{}/apis", s.ops), json!({"ids": apis}), StatusCode::OK).await;
    // "wide" may delete users, which ops can't.
    let (_, body) =
        call(&s.app, Method::POST, "/api/roles", Some(&s.admin), Some(json!({"name": "Wide", "code": "wide"}))).await;
    let wide = body["data"].clone();
    let delete_user = api_id(&s.app, &s.admin, "DELETE", "/api/users/{id}").await;
    put(&s.app, &s.admin, &format!("/api/roles/{wide}/apis"), json!({"ids": [delete_user]}), StatusCode::OK).await;
    let admin_role = role_id(&s.app, &s.admin, "admin").await;

    let tenant = |code: &str, template: Value| {
        json!({"code": code, "name": code, "admin_username": format!("{code}_admin"),
               "admin_password": USER_PASSWORD, "template_role_id": template})
    };
    for template in [wide.clone(), admin_role] {
        let (status, body) =
            call(&s.app, Method::POST, "/api/tenants", Some(&s.mallory), Some(tenant("t_beyond", template))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let (_, list) = call(&s.app, Method::GET, "/api/tenants", Some(&s.admin), None).await;
    assert_eq!(list["data"]["total"], 0, "nothing was created: {list}");

    // Their own role as the template is fine.
    let (status, body) =
        call(&s.app, Method::POST, "/api/tenants", Some(&s.mallory), Some(tenant("t_ops", s.ops.clone()))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // The default package, cut down to what ops holds.
    let (status, body) =
        call(&s.app, Method::POST, "/api/tenants", Some(&s.mallory), Some(tenant("t_default", Value::Null))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let t_admin = login(&s.app, "t_default_admin").await;
    let (status, _) = call(&s.app, Method::GET, "/api/users", Some(&t_admin), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&s.app, Method::GET, "/api/departments", Some(&t_admin), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "ops never had departments");

    // A platform admin isn't limited: any platform template, and the full default package.
    let (status, body) = call(&s.app, Method::POST, "/api/tenants", Some(&s.admin), Some(tenant("t_wide", wide))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) =
        call(&s.app, Method::POST, "/api/tenants", Some(&s.admin), Some(tenant("t_full", Value::Null))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let full = login(&s.app, "t_full_admin").await;
    let (status, _) = call(&s.app, Method::GET, "/api/departments", Some(&full), None).await;
    assert_eq!(status, StatusCode::OK);
}
