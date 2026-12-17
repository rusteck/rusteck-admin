//! Scheduled jobs.

use axum::http::{Method, StatusCode};
use rusteck_server::auth::Jwt;
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn jobs_validate_run_and_record() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let (_, jobs) = call(&app, Method::GET, "/api/jobs", Some(&admin), None).await;
    let seeded: Vec<&str> = jobs["data"].as_array().unwrap().iter().map(|j| j["handler"].as_str().unwrap()).collect();
    assert!(seeded.contains(&"clean_revoked_tokens"), "{seeded:?}");

    let job = |cron: &str, args: &str| json!({"name": "t", "handler": "clean_operation_logs", "cron": cron, "args": args, "enabled": true});
    let (status, _) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job("nope", "{}"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job("0 3 * * *", "[1]"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut unknown = job("0 3 * * *", "");
    unknown["handler"] = json!("rm_rf");
    let (status, _) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(unknown)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) =
        call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job("0 3 * * *", r#"{"keep_days": 0}"#))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let id = body["data"].clone();
    let (_, run) = call(&app, Method::POST, &format!("/api/jobs/{id}/run"), Some(&admin), None).await;
    assert_eq!((run["data"]["success"].as_bool(), run["data"]["trigger"].as_str()), (Some(false), Some("manual")));
    let fixed = job("0 3 * * *", r#"{"keep_days": 30}"#);
    call(&app, Method::PUT, &format!("/api/jobs/{id}"), Some(&admin), Some(fixed)).await;
    let (_, run) = call(&app, Method::POST, &format!("/api/jobs/{id}/run"), Some(&admin), None).await;
    assert_eq!(run["data"]["success"], true, "{run}");
    let (_, logs) = call(&app, Method::GET, &format!("/api/jobs/{id}/logs"), Some(&admin), None).await;
    assert_eq!(logs["data"]["total"], 2);

    let (status, preview) =
        call(&app, Method::GET, "/api/jobs/cron-preview?cron=0%203%20*%20*%20*", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["data"]["next"].as_array().unwrap().len(), 5);
}

#[tokio::test]
async fn scheduler_runs_due_jobs() {
    let db = test_db().await;
    let settings = rusteck_server::Settings { scheduler: true, ..Default::default() };
    let app = rusteck_server::build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let every_second =
        json!({"name": "tick", "handler": "clean_revoked_tokens", "cron": "* * * * * *", "enabled": true});
    let (_, body) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(every_second)).await;
    let id = body["data"].clone();
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    let (_, logs) = call(&app, Method::GET, &format!("/api/jobs/{id}/logs"), Some(&admin), None).await;
    let total = logs["data"]["total"].as_u64().unwrap();
    assert!((1..=3).contains(&total), "ran {total} times");
    assert_eq!(logs["data"]["list"][0]["trigger"], "schedule");
}
