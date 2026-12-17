//! Export templates.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::*;

#[tokio::test]
async fn export_templates_round_trip_a_table_and_keep_secrets_out() {
    use rusteck_server::excel;
    let app = app().await;
    let admin = login(&app, "admin").await;
    let template = |table: &str, columns: Value| {
        json!({"key": "params", "name": "Parameters", "table_name": table, "columns": columns,
            "conditions": [{"column": "key", "op": "like", "param": "kw"}], "order_by": "key", "import_enabled": true})
    };
    let cols = json!([{"column": "key", "header": "Key"}, {"column": "name", "header": "Name"},
        {"column": "value", "header": "Value"}, {"column": "public", "header": "Public"}]);
    // Secrets and internal tables are off limits; unknown columns are refused.
    for (table, columns) in [
        ("sys_users", json!([{"column": "password", "header": "P"}])),
        ("sys_api_tokens", json!([{"column": "name", "header": "N"}])),
        ("sys_params", json!([{"column": "nope", "header": "N"}])),
        ("sys_params; DROP TABLE sys_users", json!([{"column": "key", "header": "K"}])),
    ] {
        let (status, body) =
            call(&app, Method::POST, "/api/export-templates", Some(&admin), Some(template(table, columns))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{table}: {body}");
    }
    let (_, cols_of_users) =
        call(&app, Method::GET, "/api/export-templates/tables/sys_users", Some(&admin), None).await;
    assert!(!cols_of_users.to_string().contains("password"));

    let (status, body) =
        call(&app, Method::POST, "/api/export-templates", Some(&admin), Some(template("sys_params", cols))).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Import two rows (one boolean in words), all or nothing.
    let sheet = excel::workbook(
        "P",
        &["Key", "Name", "Value", "Public"],
        vec![
            vec!["shop.currency".into(), "Currency".into(), "CNY".into(), "是".into()],
            vec!["shop.tax".into(), "Tax".into(), 13_i64.into(), "false".into()],
        ],
    )
    .unwrap();
    let (status, res) = upload(&app, "/api/export-templates/params/import", &admin, "p.xlsx", &sheet).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["imported"], 2);
    let bad = excel::workbook(
        "P",
        &["Key", "Name", "Value", "Public"],
        vec![
            vec!["shop.a".into(), "A".into(), "1".into(), "true".into()],
            vec!["shop.b".into(), "B".into(), "2".into(), "maybe".into()],
        ],
    )
    .unwrap();
    let (status, res) = upload(&app, "/api/export-templates/params/import", &admin, "p.xlsx", &bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["msg"].as_str().unwrap().starts_with("row 3"), "{res}");

    // Export with the condition fed from the query string.
    let (status, bytes) = download(&app, "/api/export-templates/params/export?kw=shop.", &admin).await;
    assert_eq!(status, StatusCode::OK);
    let rows = excel::read_rows(&bytes).unwrap();
    assert_eq!(rows.len(), 2, "shop.a was rolled back");
    assert_eq!((rows[0]["key"].as_str(), rows[0]["public"].as_str()), ("shop.currency", "true"));
    assert_eq!(rows[1]["value"], "13");
    let (_, sample) = download(&app, "/api/export-templates/params/sample", &admin).await;
    assert!(excel::read_rows(&sample).is_err() || excel::read_rows(&sample).unwrap().is_empty());
}

#[tokio::test]
async fn export_templates_can_be_limited_to_roles() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let (_, roles) = call(&app, Method::GET, "/api/roles", Some(&admin), None).await;
    let role = |code: &str| roles["data"].as_array().unwrap().iter().find(|r| r["code"] == code).unwrap()["id"].clone();
    let (_, apis) = call(&app, Method::GET, "/api/apis?page_size=500", Some(&admin), None).await;
    let api = |method: &str, path: &str| {
        apis["data"]["list"].as_array().unwrap().iter().find(|a| a["path"] == path && a["method"] == method).unwrap()
            ["id"]
            .clone()
    };
    for (key, roles) in
        [("open", json!([])), ("users-only", json!([role("user")])), ("admins-only", json!([role("admin")]))]
    {
        let body = json!({"key": key, "name": key, "table_name": "sys_params", "role_ids": roles,
            "columns": [{"column": "key", "header": "Key"}]});
        let (status, res) = call(&app, Method::POST, "/api/export-templates", Some(&admin), Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{res}");
    }
    let keys = |v: &Value| {
        v["data"].as_array().unwrap().iter().map(|t| t["key"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };

    // Without the export API nothing is offered.
    let (_, none) =
        call(&app, Method::GET, "/api/export-templates/available?table=sys_params", Some(&demo), None).await;
    assert_eq!(keys(&none), Vec::<String>::new());
    let grant = json!({"ids": [api("GET", "/api/export-templates/{key}/export")]});
    call(&app, Method::PUT, &format!("/api/roles/{}/apis", role("user")), Some(&admin), Some(grant)).await;

    let (_, offered) =
        call(&app, Method::GET, "/api/export-templates/available?table=sys_params", Some(&demo), None).await;
    assert_eq!(keys(&offered), ["open", "users-only"]);
    assert_eq!(offered["data"][0]["can_import"], false);
    let (status, _) = raw(&app, Method::GET, "/api/export-templates/users-only/export", &demo, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = raw(&app, Method::GET, "/api/export-templates/admins-only/export", &demo, vec![]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, all) = call(&app, Method::GET, "/api/export-templates/available", Some(&admin), None).await;
    assert_eq!(keys(&all).len(), 3);
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/export-templates",
        Some(&admin),
        Some(json!({"key": "available", "name": "x", "table_name": "sys_params", "columns": [{"column": "key", "header": "K"}]})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "reserved key");
}
