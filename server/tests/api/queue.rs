//! Background tasks, exports through them, and notifications.

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use chrono::Utc;
use http_body_util::BodyExt;
use rusteck_server::{
    Settings,
    auth::Jwt,
    build_app_with,
    entity::queue_job,
    plugins::{self, Plugin},
    queue::{Permanent, Task},
};
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait, Set};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::common::*;

/// Tasks that fail in each way a task can.
struct TaskPlugin;

impl Plugin for TaskPlugin {
    fn name(&self) -> &'static str {
        "task_test"
    }
    fn version(&self) -> &'static str {
        "1"
    }
    fn description(&self) -> &'static str {
        ""
    }
    fn tasks(&self) -> Vec<Task> {
        let flaky = Task {
            key: "test_flaky",
            description: "Works from the second try.",
            max_attempts: 3,
            timeout: Duration::from_secs(5),
            run: |_, run, _| {
                Box::pin(async move {
                    anyhow::ensure!(run.attempt > 1, "first try fails");
                    Ok("second try".into())
                })
            },
            on_failed: None,
        };
        vec![
            flaky.clone(),
            Task {
                key: "test_panic",
                max_attempts: 1,
                run: |_, _, _| Box::pin(async { panic!("boom") }),
                ..flaky.clone()
            },
            Task {
                key: "test_permanent",
                run: |_, _, _| Box::pin(async { Err(Permanent("no use".into()).into()) }),
                ..flaky.clone()
            },
            Task {
                key: "test_slow",
                max_attempts: 1,
                timeout: Duration::from_millis(50),
                run: |_, _, _| {
                    Box::pin(async {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        Ok(String::new())
                    })
                },
                ..flaky
            },
        ]
    }
}

async fn app_with_tasks() -> (Router, DatabaseConnection) {
    let db = test_db().await;
    let mut plugins = plugins::installed();
    plugins.push(std::sync::Arc::new(TaskPlugin));
    let settings = Settings { plugins, ..test_settings_with_queue() };
    (build_app_with(db.clone(), Jwt::new("test-secret", 1), settings).await.unwrap(), db)
}

fn pending(task: &str) -> queue_job::ActiveModel {
    let now = Utc::now();
    queue_job::ActiveModel {
        task: Set(task.into()),
        payload: Set(r#"{"a":1}"#.into()),
        sensitive: Set(false),
        status: Set("pending".into()),
        attempts: Set(0),
        max_attempts: Set(3),
        run_at: Set(now.into()),
        created_at: Set(now.into()),
        ..Default::default()
    }
}

async fn wait_for(db: &DatabaseConnection, id: i64, done: impl Fn(&queue_job::Model) -> bool) -> queue_job::Model {
    for _ in 0..100 {
        let job = queue_job::Entity::find_by_id(id).one(db).await.unwrap().unwrap();
        if done(&job) {
            return job;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("job {id} did not get there: {:?}", queue_job::Entity::find_by_id(id).one(db).await);
}

#[tokio::test]
async fn tasks_are_retried_given_up_and_taken_over() {
    let (app, db) = app_with_tasks().await;
    let admin = login(&app, "admin").await;

    // A failure waits for its retry; moving the time forward lets it run.
    let flaky = pending("test_flaky").insert(&db).await.unwrap();
    let job = wait_for(&db, flaky.id, |j| j.attempts == 1 && j.status == "pending").await;
    assert_eq!(job.message.as_deref(), Some("first try fails"));
    assert!(job.run_at > Utc::now(), "it backs off");
    queue_job::ActiveModel { id: Set(flaky.id), run_at: Set(Utc::now().into()), ..Default::default() }
        .update(&db)
        .await
        .unwrap();
    let job = wait_for(&db, flaky.id, |j| j.status == "done").await;
    assert_eq!((job.attempts, job.message.as_deref()), (2, Some("second try")));

    // Given up at once, and the secret goes with it.
    let permanent = queue_job::ActiveModel { sensitive: Set(true), ..pending("test_permanent") };
    let permanent = permanent.insert(&db).await.unwrap();
    let job = wait_for(&db, permanent.id, |j| j.status == "failed").await;
    assert_eq!((job.attempts, job.message.as_deref(), job.payload.as_str()), (1, Some("no use"), "{}"));

    for (key, why) in [("test_panic", "panicked: boom"), ("test_slow", "timed out"), ("no_such_task", "unknown task")] {
        let one = queue_job::ActiveModel { max_attempts: Set(1), ..pending(key) }.insert(&db).await.unwrap();
        let job = wait_for(&db, one.id, |j| j.status == "failed").await;
        assert!(job.message.as_deref().unwrap().starts_with(why), "{job:?}");
    }

    // A worker that died: its job is taken over, unless that was the last try.
    let lapsed = Utc::now() - chrono::Duration::seconds(5);
    let dead = |max| queue_job::ActiveModel {
        status: Set("running".into()),
        attempts: Set(1),
        max_attempts: Set(max),
        lease_until: Set(Some(lapsed.into())),
        ..pending("test_flaky")
    };
    let again = dead(3).insert(&db).await.unwrap();
    let last = dead(1).insert(&db).await.unwrap();
    assert_eq!(wait_for(&db, again.id, |j| j.status == "done").await.attempts, 2);
    wait_for(&db, last.id, |j| j.status == "failed").await;

    // The queue page.
    let (_, page) = call(&app, Method::GET, "/api/queue?status=failed&page_size=50", Some(&admin), None).await;
    assert_eq!(page["data"]["total"], 5);
    let secret = page["data"]["list"].as_array().unwrap().iter().find(|j| j["id"] == permanent.id).unwrap();
    assert_eq!(secret["payload"], Value::Null);
    let ids = json!({"ids": [last.id, permanent.id]});
    let (_, retried) = call(&app, Method::POST, "/api/queue/retry", Some(&admin), Some(ids.clone())).await;
    assert_eq!(retried["data"], 1, "an erased secret can't be retried");
    wait_for(&db, last.id, |j| j.status == "done").await;
    let (_, gone) = call(&app, Method::DELETE, "/api/queue", Some(&admin), Some(ids)).await;
    assert_eq!(gone["data"], 2);
    let (_, overview) = call(&app, Method::GET, "/api/queue/overview", Some(&admin), None).await;
    assert_eq!((&overview["data"]["failed"], &overview["data"]["running"]), (&json!(3), &json!(0)));
    let demo = login(&app, "demo").await;
    assert_eq!(call(&app, Method::GET, "/api/queue", Some(&demo), None).await.0, StatusCode::FORBIDDEN);
}

async fn finished_export(app: &Router, token: &str, body: Value) -> Value {
    let (status, created) = call(app, Method::POST, "/api/exports", Some(token), Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    for _ in 0..50 {
        let uri = format!("/api/exports/{}", created["data"]);
        let (_, one) = call(app, Method::GET, &uri, Some(token), None).await;
        if one["data"]["status"] != "pending" {
            return one["data"].clone();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the export never finished");
}

#[tokio::test]
async fn exports_run_in_the_background_as_their_user() {
    let app = build_app_with(test_db().await, Jwt::new("test-secret", 1), test_settings_with_queue()).await.unwrap();
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let done =
        finished_export(&app, &admin, json!({"path": "/users/export", "query": {"keyword": "demo", "page": null}}))
            .await;
    assert_eq!(done["status"], "done", "{done}");
    assert!(done["filename"].as_str().unwrap().starts_with("users-"));

    // The notification is sent just after the export is marked done.
    let subject = format!("export:{}", done["id"]);
    let mut latest = Value::Null;
    for _ in 0..50 {
        let (_, mine) = call(&app, Method::GET, "/api/notifications?unread=true", Some(&admin), None).await;
        latest = mine["data"]["list"][0]["subject"].clone();
        if latest == subject.as_str() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(latest, subject.as_str());
    let uri = format!("/api/exports/{}/download", done["id"]);
    assert_eq!(download(&app, &uri, &demo).await.0, StatusCode::NOT_FOUND, "someone else's");
    let (status, bytes) = download(&app, &uri, &admin).await;
    assert_eq!((status, &bytes[..2]), (StatusCode::OK, b"PK".as_slice()));
    let (_, mine) = call(&app, Method::GET, "/api/notifications?unread=true", Some(&admin), None).await;
    assert_eq!(mine["data"]["total"], 0, "downloading reads its notification");

    // The permission check is the export route's own.
    let refused = finished_export(&app, &demo, json!({"path": "/users/export"})).await;
    assert_eq!(refused["status"], "failed");
    assert!(refused["error"].as_str().unwrap().contains("no permission"), "{refused}");
    let (status, _) = call(&app, Method::POST, "/api/exports", Some(&admin), Some(json!({"path": "/users"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let one = format!("/api/exports/{}", done["id"]);
    assert_eq!(call(&app, Method::DELETE, &one, Some(&admin), None).await.0, StatusCode::OK);
    assert_eq!(download(&app, &uri, &admin).await.0, StatusCode::NOT_FOUND);
}

/// The next `unread` event of an open stream.
async fn next_event(body: &mut Body) -> Value {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame()).await.expect("an event in time");
        let Ok(data) = frame.unwrap().unwrap().into_data() else { continue };
        let text = String::from_utf8(data.to_vec()).unwrap();
        if let Some(json) = text.lines().find_map(|l| l.strip_prefix("data: ")) {
            return serde_json::from_str(json).unwrap();
        }
    }
}

async fn open_stream(app: &Router, token: &str) -> Body {
    let req = Request::get("/api/notifications/stream")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    app.clone().oneshot(req).await.unwrap().into_body()
}

#[tokio::test]
async fn notifications_reach_streams_on_other_instances() {
    let Ok(redis_url) = std::env::var("TEST_REDIS_URL") else { return };
    let db = test_db().await;
    let instance = |db: DatabaseConnection| {
        let settings = Settings { redis_url: Some(redis_url.clone()), ..test_settings() };
        async move { build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap() }
    };
    let (a, b) = (instance(db.clone()).await, instance(db).await);
    // Subscriptions are set up in the background.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let admin = login(&a, "admin").await;
    let mut stream = open_stream(&b, &admin).await;
    assert_eq!(next_event(&mut stream).await["unread"], 0);
    let message = json!({"title": "Hi", "all": true});
    call(&a, Method::POST, "/api/notifications/send", Some(&admin), Some(message)).await;
    assert_eq!(next_event(&mut stream).await["unread"], 1);
}

#[tokio::test]
async fn notifications_arrive_live_and_stay_private() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let mut stream = open_stream(&app, &demo).await;
    assert_eq!(next_event(&mut stream).await["unread"], 0);

    let user_role = role_id(&app, &admin, "user").await;
    let message = json!({"title": "Maintenance tonight", "body": "22:00", "link": "/profile", "level": "warning", "role_ids": [user_role]});
    let (status, sent) = call(&app, Method::POST, "/api/notifications/send", Some(&admin), Some(message.clone())).await;
    assert_eq!((status, &sent["data"]), (StatusCode::OK, &json!(1)), "{sent}");
    let event = next_event(&mut stream).await;
    assert_eq!((&event["unread"], &event["latest"]["title"]), (&json!(1), &json!("Maintenance tonight")));
    let id = event["latest"]["id"].clone();

    // Others neither see nor touch it.
    let ids = json!({"ids": [id]});
    let (_, theirs) = call(&app, Method::GET, "/api/notifications", Some(&admin), None).await;
    assert_eq!(theirs["data"]["total"], 0);
    call(&app, Method::DELETE, "/api/notifications", Some(&admin), Some(ids.clone())).await;
    let (_, mine) = call(&app, Method::GET, "/api/notifications", Some(&demo), None).await;
    assert_eq!((&mine["data"]["total"], &mine["data"]["list"][0]["sender"]), (&json!(1), &json!("admin")));
    call(&app, Method::PUT, "/api/notifications/read", Some(&demo), Some(ids)).await;
    assert_eq!(next_event(&mut stream).await["unread"], 0);

    let (status, _) = call(&app, Method::POST, "/api/notifications/send", Some(&demo), Some(message.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for link in ["https://evil.example", "//evil.example", "javascript:alert(1)", "/\\evil.example"] {
        let mut bad = message.clone();
        bad["link"] = json!(link);
        let (status, _) = call(&app, Method::POST, "/api/notifications/send", Some(&admin), Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{link}");
    }
}

#[tokio::test]
async fn a_tenant_notifies_only_its_own_people() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let body = json!({"code": "acme", "name": "Acme", "admin_username": "acme_admin", "admin_password": "12345678"});
    call(&app, Method::POST, "/api/tenants", Some(&admin), Some(body)).await;
    let acme = login(&app, "acme_admin").await;
    let all = json!({"title": "Hi", "all": true});
    let (_, sent) = call(&app, Method::POST, "/api/notifications/send", Some(&acme), Some(all)).await;
    assert_eq!(sent["data"], 1, "{sent}");
    let named = json!({"title": "Hi", "user_ids": [1, 2]});
    let (status, _) = call(&app, Method::POST, "/api/notifications/send", Some(&acme), Some(named)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, Method::GET, "/api/queue", Some(&acme), None).await.0, StatusCode::FORBIDDEN);
}
