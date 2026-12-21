//! Acting as one role (`PUT /api/auth/role`) beyond `permissions::switching_roles_narrows_permissions`:
//! only held roles, what changes with the switch, and what happens when the role is taken away.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};

use crate::common::*;

async fn switch(app: &Router, token: &str, role: Value) -> StatusCode {
    call(app, Method::PUT, "/api/auth/role", Some(token), Some(json!({"role_id": role}))).await.0
}

async fn me(app: &Router, token: &str) -> Value {
    let (status, body) = call(app, Method::GET, "/api/auth/me", Some(token), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["data"].clone()
}

fn menu_paths(tree: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for m in tree.as_array().into_iter().flatten() {
        out.push(m["path"].as_str().unwrap_or_default().to_owned());
        out.extend(menu_paths(&m["children"]));
    }
    out
}

/// `bob` holds `admin` and `user`.
async fn two_role_user(app: &Router, admin: &str) -> (i64, Value, Value) {
    let user_role = role_id(app, admin, "user").await;
    let admin_role = role_id(app, admin, "admin").await;
    let bob =
        json!({"username": "bob", "password": "12345678", "nickname": "Bob", "role_ids": [admin_role, user_role]});
    let (status, body) = call(app, Method::POST, "/api/users", Some(admin), Some(bob)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (body["data"].as_i64().unwrap(), admin_role, user_role)
}

#[tokio::test]
async fn only_held_roles_can_be_taken() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, _, user_role) = two_role_user(&app, &admin).await;
    let (status, other) =
        call(&app, Method::POST, "/api/roles", Some(&admin), Some(json!({"name": "Other", "code": "other"}))).await;
    assert_eq!(status, StatusCode::OK, "{other}");
    let demo = login(&app, "demo").await;

    assert_eq!(
        call(&app, Method::PUT, "/api/auth/role", None, Some(json!({"role_id": null}))).await.0,
        StatusCode::UNAUTHORIZED
    );
    // demo holds only `user`: an existing role it doesn't hold, a missing one, admin.
    let admin_role = role_id(&app, &admin, "admin").await;
    for role in [other["data"].clone(), json!(999_999), admin_role] {
        assert_eq!(switch(&app, &demo, role.clone()).await, StatusCode::FORBIDDEN, "{role}");
    }
    assert_eq!(me(&app, &demo).await["active_role_id"], Value::Null, "nothing changed");
    // Its own single role, and back to all roles, are fine.
    assert_eq!(switch(&app, &demo, user_role.clone()).await, StatusCode::OK);
    assert_eq!(me(&app, &demo).await["active_role_id"], user_role);
    assert_eq!(switch(&app, &demo, Value::Null).await, StatusCode::OK);
    assert_eq!(me(&app, &demo).await["active_role_id"], Value::Null);
}

#[tokio::test]
async fn the_switch_changes_menus_buttons_and_every_session() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, admin_role, user_role) = two_role_user(&app, &admin).await;
    let bob = login(&app, "bob").await;
    let other_session = login(&app, "bob").await;
    let full_menus = menu_paths(&call(&app, Method::GET, "/api/auth/menus", Some(&bob), None).await.1["data"]);
    let full = me(&app, &bob).await;
    assert_eq!(full["is_admin"], true);

    assert_eq!(switch(&app, &bob, user_role.clone()).await, StatusCode::OK);
    let narrow = me(&app, &bob).await;
    assert_eq!((narrow["is_admin"].as_bool(), &narrow["active_role_id"]), (Some(false), &user_role));
    assert_eq!(narrow["roles"].as_array().unwrap().len(), 2, "still lists every role held");
    assert!(narrow["permissions"].as_array().unwrap().len() < full["permissions"].as_array().unwrap().len());
    let menus = menu_paths(&call(&app, Method::GET, "/api/auth/menus", Some(&bob), None).await.1["data"]);
    assert!(menus.len() < full_menus.len(), "{menus:?}");
    assert!(!menus.iter().any(|p| p == "/system/roles"), "{menus:?}");
    assert_eq!(call(&app, Method::GET, "/api/roles", Some(&bob), None).await.0, StatusCode::FORBIDDEN);

    // The choice is the account's, not the session's: other and later sessions act the same way.
    assert_eq!(me(&app, &other_session).await["active_role_id"], user_role);
    let later = login(&app, "bob").await;
    assert_eq!(call(&app, Method::GET, "/api/roles", Some(&later), None).await.0, StatusCode::FORBIDDEN);

    // Switching to the admin role explicitly restores everything.
    assert_eq!(switch(&app, &bob, admin_role.clone()).await, StatusCode::OK);
    assert_eq!(call(&app, Method::GET, "/api/roles", Some(&bob), None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn losing_the_active_role_falls_back_to_the_rest() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (bob_id, admin_role, user_role) = two_role_user(&app, &admin).await;
    let bob = login(&app, "bob").await;
    assert_eq!(switch(&app, &bob, admin_role.clone()).await, StatusCode::OK);

    // The admin role is taken away while bob acts as it.
    let edit = json!({"nickname": "Bob", "enabled": true, "role_ids": [user_role]});
    let (status, body) = call(&app, Method::PUT, &format!("/api/users/{bob_id}"), Some(&admin), Some(edit)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let now = me(&app, &bob).await;
    assert_eq!((now["active_role_id"].clone(), now["is_admin"].as_bool()), (Value::Null, Some(false)), "{now}");
    assert_eq!(call(&app, Method::GET, "/api/roles", Some(&bob), None).await.0, StatusCode::FORBIDDEN);

    // The choice stays saved: given the role back, bob acts as it again.
    let edit = json!({"nickname": "Bob", "enabled": true, "role_ids": [admin_role, user_role]});
    call(&app, Method::PUT, &format!("/api/users/{bob_id}"), Some(&admin), Some(edit)).await;
    let now = me(&app, &bob).await;
    assert_eq!((now["active_role_id"].clone(), now["is_admin"].as_bool()), (admin_role, Some(true)), "{now}");
    assert_eq!(switch(&app, &bob, user_role.clone()).await, StatusCode::OK);
    assert_eq!(me(&app, &bob).await["active_role_id"], user_role);
}
