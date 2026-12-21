//! Liveness, readiness, metrics and validation errors.

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

use crate::common::*;

#[tokio::test]
async fn healthz_and_readyz_are_public() {
    let app = app().await;
    let (status, body) = call(&app, Method::GET, "/api/healthz", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");

    let (status, body) = call(&app, Method::GET, "/api/readyz", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn metrics_requires_permission_and_is_prometheus() {
    let app = app().await;
    let anon = Request::builder().method(Method::GET).uri("/api/metrics").body(Body::empty()).unwrap();
    assert_eq!(app.clone().oneshot(anon).await.unwrap().status(), StatusCode::UNAUTHORIZED);

    let demo = login(&app, "demo").await;
    let (status, _) = call(&app, Method::GET, "/api/metrics", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let admin = login(&app, "admin").await;
    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/metrics")
        .header(header::AUTHORIZATION, format!("Bearer {admin}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("text/plain; version=0.0.4; charset=utf-8")
    );
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("rusteck_up 1"));
    assert!(text.contains("rusteck_db_ok 1"));
    assert!(text.contains("rusteck_start_time_seconds"));
}

#[tokio::test]
async fn request_id_header_on_response() {
    let app = app().await;
    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/healthz")
        .header("x-request-id", "trace-abc")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.headers().get("x-request-id").and_then(|v| v.to_str().ok()), Some("trace-abc"));
}

#[tokio::test]
async fn create_user_validation_returns_fields() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin),
        Some(json!({"username": "", "password": "x", "nickname": ""})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], 422);
    let fields = body["data"]["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 2);
    let names: Vec<&str> = fields.iter().map(|f| f["field"].as_str().unwrap()).collect();
    assert!(names.contains(&"username"));
    assert!(names.contains(&"password"));
}

/// Swagger UI ships inside the binary (its assets are unpacked at build time) next to the spec.
#[tokio::test]
async fn swagger_ui_and_spec_are_served() {
    let app = app().await;
    let (status, spec) = call(&app, Method::GET, "/api-docs/openapi.json", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(spec["openapi"].as_str().is_some_and(|v| v.starts_with('3')), "{}", spec["openapi"]);
    assert!(spec["paths"]["/api/auth/login"].is_object());
    let get = |uri: &str| Request::get(uri).body(Body::empty()).unwrap();
    let res = app.clone().oneshot(get("/swagger-ui/")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = res.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&html).contains("swagger"), "Swagger UI index page");
    let res = app.clone().oneshot(get("/swagger-ui/swagger-ui-bundle.js")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}
