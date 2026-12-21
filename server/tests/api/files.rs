//! Media library and storage backends.

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use rusteck_server::auth::Jwt;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::common::*;

#[tokio::test]
async fn files_upload_serve_and_delete() {
    let dir = std::env::temp_dir().join(format!("rusteck-test-{}", std::process::id()));
    let settings = rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::new(dir.clone(), 1024),
        ..test_settings()
    };
    let db = test_db().await;
    let app = rusteck_server::build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;

    let (status, body) = upload(&app, "/api/files", &admin, "../evil.html", b"<script>").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = upload(&app, "/api/files", &admin, "big.png", &[0u8; 2048]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "over the size limit");

    let (status, body) = upload(&app, "/api/files", &admin, "dir/photo.PNG", b"\x89PNG fake").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let file = &body["data"][0];
    assert_eq!((file["name"].as_str(), file["kind"].as_str()), (Some("photo.PNG"), Some("image")));
    let url = file["url"].as_str().unwrap().to_owned();
    let res = app.clone().oneshot(Request::get(&url).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");

    // Avatars: images only, and they land on the caller's profile.
    let demo = login(&app, "demo").await;
    let (status, _) = upload(&app, "/api/auth/avatar", &demo, "notes.txt", b"hi").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = upload(&app, "/api/auth/avatar", &demo, "me.jpg", b"jpeg").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;
    assert_eq!(me["data"]["avatar"], body["data"]);

    let (status, _) = call(&app, Method::DELETE, "/api/files", Some(&admin), Some(json!({"ids": [file["id"]]}))).await;
    assert_eq!(status, StatusCode::OK);
    let res = app.clone().oneshot(Request::get(&url).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn bucket_storage_and_chunked_uploads() {
    let parts = std::env::temp_dir().join(format!("rusteck-parts-{}", uuid::Uuid::new_v4()));
    let bucket = std::sync::Arc::new(object_store::memory::InMemory::new());
    let settings = || rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::with_store(parts.clone(), bucket.clone(), "s3", None, 1024 * 1024),
        ..test_settings()
    };
    let db = test_db().await;
    let app = rusteck_server::build_app_with(db.clone(), Jwt::new("test-secret", 24), settings()).await.unwrap();
    // A second instance on the same bucket and database.
    let other = rusteck_server::build_app_with(db, Jwt::new("test-secret", 24), settings()).await.unwrap();
    let admin = login(&app, "admin").await;

    // A plain upload lands in the bucket and is served through the server.
    let (status, body) = upload(&app, "/api/files", &admin, "note.txt", b"hello bucket").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let url = body["data"][0]["url"].as_str().unwrap().to_owned();
    assert!(url.starts_with("/uploads/"));
    let (status, got) = raw(&app, Method::GET, &url, &admin, vec![]).await;
    assert_eq!((status, got.as_slice()), (StatusCode::OK, &b"hello bucket"[..]));

    // Chunked: 150 000 bytes in 64 KiB pieces = 3 pieces, sent out of order with a break.
    let data: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
    let start = json!({"name": "big.zip", "size": data.len(), "chunk_size": 65536, "fingerprint": "big.zip-1"});
    let (status, s) = call(&app, Method::POST, "/api/files/chunked", Some(&admin), Some(start.clone())).await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let id = s["data"]["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(s["data"]["chunks"], 3);
    let piece = |i: usize| data[i * 65536..((i + 1) * 65536).min(data.len())].to_vec();
    for i in [2, 0] {
        let (status, _) = raw(&app, Method::PUT, &format!("/api/files/chunked/{id}/{i}"), &admin, piece(i)).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = raw(&app, Method::PUT, &format!("/api/files/chunked/{id}/1"), &admin, vec![1; 10]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a short middle piece is refused");
    let (status, _) = raw(&app, Method::PUT, &format!("/api/files/chunked/{id}/3"), &admin, vec![1; 10]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "out of range");
    let (status, _) = call(&app, Method::POST, &format!("/api/files/chunked/{id}/complete"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "piece 1 is missing");
    // Starting again with the same fingerprint resumes.
    let (_, s) = call(&app, Method::POST, "/api/files/chunked", Some(&admin), Some(start)).await;
    assert_eq!((s["data"]["upload_id"].as_str(), &s["data"]["received"]), (Some(id.as_str()), &json!([0, 2])));
    let (status, _) = raw(&app, Method::GET, &format!("/uploads/_parts/{id}/0"), &admin, vec![]).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "pieces are never served");
    // The last piece goes to the other instance; the first one still finishes the upload.
    let (status, _) = raw(&other, Method::PUT, &format!("/api/files/chunked/{id}/1"), &admin, piece(1)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, done) =
        call(&app, Method::POST, &format!("/api/files/chunked/{id}/complete"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["data"]["size"], 150_000);
    let (_, got) = raw(&app, Method::GET, done["data"]["url"].as_str().unwrap(), &admin, vec![]).await;
    assert!(got == data, "joined file matches");
    let left: Vec<_> = futures::TryStreamExt::try_collect::<Vec<_>>(object_store::ObjectStore::list(
        bucket.as_ref(),
        Some(&object_store::path::Path::from("_parts")),
    ))
    .await
    .unwrap();
    assert!(left.is_empty(), "pieces are cleaned up: {left:?}");

    // Limits and bad ids.
    let big = json!({"name": "huge.zip", "size": 2 * 1024 * 1024, "chunk_size": 65536, "fingerprint": "x"});
    let (status, _) = call(&app, Method::POST, "/api/files/chunked", Some(&admin), Some(big)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = raw(&app, Method::PUT, "/api/files/chunked/..%2Fetc/0", &admin, vec![1]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Deleting removes it from the bucket.
    let ids = json!({"ids": [body["data"][0]["id"].clone()]});
    call(&app, Method::DELETE, "/api/files", Some(&admin), Some(ids)).await;
    let (status, _) = raw(&app, Method::GET, &url, &admin, vec![]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn media_categories_hold_files_and_fold_into_their_parent() {
    let dir = std::env::temp_dir().join(format!("rusteck-cat-{}", uuid::Uuid::new_v4().simple()));
    let settings = rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::new(dir.clone(), 1024),
        ..test_settings()
    };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let mk = |name: &str, parent: Option<i64>| json!({"name": name, "parent_id": parent});
    let (_, top) = call(&app, Method::POST, "/api/file-categories", Some(&admin), Some(mk("Marketing", None))).await;
    let top = top["data"].as_i64().unwrap();
    let (_, sub) = call(&app, Method::POST, "/api/file-categories", Some(&admin), Some(mk("Banners", Some(top)))).await;
    let sub = sub["data"].as_i64().unwrap();
    // No cycles.
    let (status, _) =
        call(&app, Method::PUT, &format!("/api/file-categories/{top}"), Some(&admin), Some(mk("Marketing", Some(sub))))
            .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = upload(&app, &format!("/api/files?category_id={sub}"), &admin, "a.png", b"\x89PNG one").await;
    assert_eq!(status, StatusCode::OK);
    let (_, loose) = upload(&app, "/api/files", &admin, "b.png", b"\x89PNG two").await;
    let loose_id = loose["data"][0]["id"].as_i64().unwrap();
    assert_eq!(
        upload(&app, "/api/files?category_id=9999", &admin, "c.png", b"\x89PNG").await.0,
        StatusCode::BAD_REQUEST
    );

    let count = |q: String| {
        let app = app.clone();
        let admin = admin.clone();
        async move {
            call(&app, Method::GET, &format!("/api/files?{q}"), Some(&admin), None).await.1["data"]["total"].clone()
        }
    };
    assert_eq!(count(format!("category={top}")).await, 1, "a category lists its subcategories' files");
    assert_eq!(count("category=none".into()).await, 1);

    let (_, moved) = call(
        &app,
        Method::PUT,
        "/api/files/category",
        Some(&admin),
        Some(json!({"ids": [loose_id], "category_id": top})),
    )
    .await;
    assert_eq!(moved["data"], 1);
    let (_, cats) = call(&app, Method::GET, "/api/file-categories", Some(&admin), None).await;
    assert_eq!(cats["data"]["uncategorised"], 0);

    // Deleting Marketing moves its file and Banners to the top level.
    assert_eq!(
        call(&app, Method::DELETE, &format!("/api/file-categories/{top}"), Some(&admin), None).await.0,
        StatusCode::OK
    );
    let (_, cats) = call(&app, Method::GET, "/api/file-categories", Some(&admin), None).await;
    assert_eq!(cats["data"]["list"].as_array().unwrap().len(), 1);
    assert_eq!(cats["data"]["list"][0]["parent_id"], Value::Null);
    assert_eq!(cats["data"]["uncategorised"], 1);
    assert_eq!(count(format!("category={sub}")).await, 1);
    let _ = std::fs::remove_dir_all(dir);
}

/// The media library's name search takes `%` and `_` literally.
#[tokio::test]
async fn file_search_matches_wildcards_literally() {
    let dir = std::env::temp_dir().join(format!("rusteck-like-{}", uuid::Uuid::new_v4().simple()));
    let settings = rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::new(dir.clone(), 1024),
        ..test_settings()
    };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    for name in ["a_b.png", "axb.png", "100%.png", "1000.png"] {
        let (status, body) = upload(&app, "/api/files", &admin, name, b"\x89PNG fake").await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let names = |keyword: &'static str| {
        let (app, admin) = (app.clone(), admin.clone());
        async move {
            let (_, res) = call(&app, Method::GET, &format!("/api/files?keyword={keyword}"), Some(&admin), None).await;
            let list: Vec<Value> = res["data"]["list"].as_array().unwrap().clone();
            list.iter().map(|f| f["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
        }
    };
    assert_eq!(names("a_b").await, ["a_b.png"]);
    assert_eq!(names("100%25").await, ["100%.png"]);
    assert_eq!(names(".png").await.len(), 4);
    let _ = std::fs::remove_dir_all(dir);
}
