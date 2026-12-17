//! Form designer.

use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn forms_are_designed_filled_and_exported() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let schema = json!({"fields": [
        {"kind": "text", "name": "name", "label": "Name", "required": true},
        {"kind": "select", "name": "gender", "label": "Gender", "dict": "gender"},
        {"kind": "checkbox", "name": "days", "label": "Days", "options": [{"label": "Mon", "value": "mon"}, {"label": "Tue", "value": "tue"}]},
    ]});
    let body = json!({"key": "signup", "name": "Sign-up", "schema": schema});
    let (status, id) = call(&app, Method::POST, "/api/forms", Some(&admin), Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{id}");
    let id = id["data"].as_i64().unwrap();
    let (status, _) = call(&app, Method::POST, "/api/forms", Some(&admin), Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Managing forms needs the permission; filling one only a session.
    assert_eq!(call(&app, Method::GET, "/api/forms", Some(&demo), None).await.0, StatusCode::FORBIDDEN);
    let (_, open) = call(&app, Method::GET, "/api/forms/fill/signup", Some(&demo), None).await;
    assert_eq!(open["data"]["dicts"]["gender"][0]["value"], "1", "{open}");
    let (status, _) =
        call(&app, Method::POST, "/api/forms/fill/signup", Some(&demo), Some(json!({"gender": "9"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let answer = json!({"name": "Ann", "gender": "2", "days": ["tue", "mon"]});
    let (status, _) = call(&app, Method::POST, "/api/forms/fill/signup", Some(&demo), Some(answer)).await;
    assert_eq!(status, StatusCode::OK);

    let (_, subs) = call(&app, Method::GET, &format!("/api/forms/{id}/submissions"), Some(&admin), None).await;
    assert_eq!(subs["data"]["total"], 1);
    assert_eq!(subs["data"]["list"][0]["username"], "demo");
    assert_eq!(subs["data"]["list"][0]["data"]["days"], json!(["tue", "mon"]));
    let (status, xlsx) = raw(&app, Method::GET, &format!("/api/forms/{id}/submissions/export"), &admin, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let rows = rusteck_server::excel::read_rows(&xlsx).unwrap();
    assert_eq!(rows[0].get("gender").map(String::as_str), Some("Female"), "{rows:?}");
    assert_eq!(rows[0].get("days").map(String::as_str), Some("Tue, Mon"));
    let (_, forms) = call(&app, Method::GET, "/api/forms", Some(&admin), None).await;
    assert_eq!(forms["data"]["list"][0]["submissions"], 1);

    // A closed form can't be opened; deleting it drops its answers.
    let closed = json!({"key": "signup", "name": "Sign-up", "schema": schema, "enabled": false});
    call(&app, Method::PUT, &format!("/api/forms/{id}"), Some(&admin), Some(closed)).await;
    assert_eq!(call(&app, Method::GET, "/api/forms/fill/signup", Some(&demo), None).await.0, StatusCode::NOT_FOUND);
    call(&app, Method::DELETE, "/api/forms", Some(&admin), Some(json!({"ids": [id]}))).await;
    let (status, _) = call(&app, Method::GET, &format!("/api/forms/{id}/submissions"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
