//! AI drafts and the MCP endpoint.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use rusteck_server::{auth::Jwt, build_app_with};
use serde_json::{Value, json};

use crate::common::*;

/// A stand-in for the Anthropic API: checks the request and answers with `answers` in turn.
async fn fake_claude(answers: Vec<Value>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<(HeaderMapLite, Value)>>>) {
    use axum::routing::post;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    let answers = std::sync::Arc::new(std::sync::Mutex::new(answers.into_iter()));
    let fake = Router::new().route(
        "/v1/messages",
        post(move |headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>| {
            let log = log.clone();
            let answers = answers.clone();
            async move {
                let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
                log.lock().unwrap().push(((h("x-api-key"), h("anthropic-version"), h("anthropic-beta")), body));
                let text = answers.lock().unwrap().next().unwrap().to_string();
                axum::Json(json!({"content": [{"type": "text", "text": text}], "stop_reason": "end_turn"}))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    (format!("http://{addr}"), seen)
}

type HeaderMapLite = (String, String, String);

#[tokio::test]
async fn ai_drafts_forms_and_specs_through_claude() {
    let bad_form = json!({"name": "x", "key": "x", "description": "", "fields": []});
    let form = json!({"name": "Leave request", "key": "leave", "description": "Ask for days off", "fields": [
        {"kind": "date", "name": "start", "label": "From", "required": true, "width": "half"},
        {"kind": "date", "name": "end", "label": "To", "required": true, "width": "half"},
        {"kind": "select", "name": "gender", "label": "Gender", "required": false, "dict": "gender"},
    ]});
    let spec = json!({"name": "books", "title": "Books", "description": "", "icon": "Book", "fields": [
        {"name": "title", "title": "Title", "kind": "string", "required": true, "searchable": true, "in_list": true, "filter": false, "dict": ""},
    ]});
    let (url, seen) = fake_claude(vec![bad_form, form, spec]).await;
    let ai = rusteck_server::ai::Ai::new(rusteck_server::ai::Provider::Anthropic, &url, "test-key", None).unwrap();
    let settings = rusteck_server::Settings { ai: Some(std::sync::Arc::new(ai)), ..test_settings() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;

    let (_, status) = call(&app, Method::GET, "/api/ai/status", Some(&admin), None).await;
    assert_eq!(status["data"]["model"], "claude-opus-5-5");
    // The first answer has no fields: it's sent back with the error and asked again.
    let (code, res) =
        call(&app, Method::POST, "/api/ai/forms", Some(&admin), Some(json!({"prompt": "leave request"}))).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["schema"]["fields"][2]["dict"], "gender");
    let (code, res) =
        call(&app, Method::POST, "/api/ai/codegen", Some(&admin), Some(json!({"prompt": "a book list"}))).await;
    assert_eq!(code, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["fields"][0]["dict"], Value::Null);

    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 3);
    let ((key, version, beta), body) = &seen[0];
    assert_eq!(
        (key.as_str(), version.as_str(), beta.as_str()),
        ("test-key", "2026-10-21", "server-side-fallback-2026-07-01")
    );
    assert_eq!(body["model"], "claude-opus-5-5");
    assert_eq!(body["fallbacks"], "default");
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    assert!(body["system"].as_str().unwrap().contains("gender"), "dictionaries are offered");
    assert!(seen[1].1["messages"][0]["content"].as_str().unwrap().contains("rejected"));

    // Without a key the endpoints say how to turn it on.
    let plain = build_app_with(test_db().await, Jwt::new("test-secret", 1), test_settings()).await.unwrap();
    let admin = login(&plain, "admin").await;
    let (code, res) = call(&plain, Method::POST, "/api/ai/forms", Some(&admin), Some(json!({"prompt": "x"}))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(res["msg"].as_str().unwrap().contains("ANTHROPIC_API_KEY"));
}

#[tokio::test]
async fn mcp_clients_use_the_api_with_the_callers_permissions() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let rpc =
        |id: i64, method: &str, params: Value| json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    let (code, init) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(rpc(1, "initialize", json!({"protocolVersion": "2025-06-18"}))),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "rusteck");
    let (code, _) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})),
    )
    .await;
    assert_eq!(code, StatusCode::ACCEPTED);
    let (_, list) = call(&app, Method::POST, "/api/mcp", Some(&admin), Some(rpc(2, "tools/list", json!({})))).await;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 2);

    let tool = |id, name: &str, args: Value| rpc(id, "tools/call", json!({"name": name, "arguments": args}));
    let (_, eps) =
        call(&app, Method::POST, "/api/mcp", Some(&admin), Some(tool(3, "list_endpoints", json!({"keyword": "dict"}))))
            .await;
    let text = eps["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("GET /api/dicts"), "{text}");
    assert!(!text.contains("/api/users"));
    let (_, users) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(tool(4, "call_endpoint", json!({"method": "GET", "path": "/api/users", "query": {"keyword": "demo"}}))),
    )
    .await;
    let text = users["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("HTTP 200") && text.contains("\"demo\""), "{text}");
    let (_, nested) = call(
        &app,
        Method::POST,
        "/api/mcp",
        Some(&admin),
        Some(tool(5, "call_endpoint", json!({"method": "POST", "path": "/api/mcp", "body": {}}))),
    )
    .await;
    assert_eq!(nested["result"]["isError"], true);

    // The endpoint is a permission like any other: demo doesn't have it.
    let demo = login(&app, "demo").await;
    let (code, _) = call(&app, Method::POST, "/api/mcp", Some(&demo), Some(rpc(1, "ping", json!({})))).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
}
