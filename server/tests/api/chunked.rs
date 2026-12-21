//! Chunked uploads on local storage: out-of-order and repeated pieces, gaps, limits, other users,
//! and ids or names that try to leave the parts area. (Bucket storage: `files::bucket_storage_and_chunked_uploads`.)

use axum::{
    Router,
    http::{Method, StatusCode},
};
use rusteck_server::auth::Jwt;
use serde_json::{Value, json};

use crate::common::*;

const PIECE: usize = 65_536;

struct Local {
    app: Router,
    dir: std::path::PathBuf,
}

impl Drop for Local {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// An app on its own upload directory with a 1 MB limit.
async fn local() -> Local {
    let dir = std::env::temp_dir().join(format!("rusteck-chunked-{}", uuid::Uuid::new_v4().simple()));
    let settings = rusteck_server::Settings {
        storage: rusteck_server::storage::Storage::new(dir.clone(), 1024 * 1024),
        ..test_settings()
    };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 24), settings).await.unwrap();
    Local { app, dir }
}

fn data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

async fn start(app: &Router, token: &str, body: Value) -> (StatusCode, Value) {
    call(app, Method::POST, "/api/files/chunked", Some(token), Some(body)).await
}

async fn put(app: &Router, token: &str, id: &str, index: &str, bytes: Vec<u8>) -> StatusCode {
    raw(app, Method::PUT, &format!("/api/files/chunked/{id}/{index}"), token, bytes).await.0
}

async fn complete(app: &Router, token: &str, id: &str) -> (StatusCode, Value) {
    call(app, Method::POST, &format!("/api/files/chunked/{id}/complete"), Some(token), None).await
}

/// Every file anywhere under `dir`, relative to it.
fn files_under(dir: &std::path::Path) -> Vec<String> {
    fn walk(base: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                out.push(path.strip_prefix(base).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

#[tokio::test]
async fn pieces_in_any_order_and_repeated_join_into_the_file() {
    let local = local().await;
    let app = &local.app;
    let admin = login(app, "admin").await;
    let file = data(4 * PIECE + 123);
    let piece = |i: usize| file[i * PIECE..((i + 1) * PIECE).min(file.len())].to_vec();
    let (status, s) = start(
        app,
        &admin,
        json!({"name": "report.pdf", "size": file.len(), "chunk_size": PIECE, "fingerprint": "report.pdf-1"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{s}");
    assert_eq!((s["data"]["chunks"].as_u64(), &s["data"]["received"]), (Some(5), &json!([])));
    let id = s["data"]["upload_id"].as_str().unwrap().to_owned();

    // Backwards, with a wrong piece first that a retry then replaces.
    assert_eq!(put(app, &admin, &id, "3", vec![0; PIECE]).await, StatusCode::OK);
    for i in [4, 3, 2, 1, 0] {
        assert_eq!(put(app, &admin, &id, &i.to_string(), piece(i)).await, StatusCode::OK, "piece {i}");
    }
    // The same piece again (a client retry after a lost response) changes nothing.
    assert_eq!(put(app, &admin, &id, "2", piece(2)).await, StatusCode::OK);
    let (_, again) = start(
        app,
        &admin,
        json!({"name": "report.pdf", "size": file.len(), "chunk_size": PIECE, "fingerprint": "report.pdf-1"}),
    )
    .await;
    assert_eq!(again["data"]["upload_id"], id.as_str(), "same fingerprint, same upload");
    assert_eq!(again["data"]["received"], json!([0, 1, 2, 3, 4]), "each piece counted once");

    let (status, done) = complete(app, &admin, &id).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        (done["data"]["name"].as_str(), done["data"]["size"].as_u64()),
        (Some("report.pdf"), Some(file.len() as u64))
    );
    let (status, got) = download(app, done["data"]["url"].as_str().unwrap(), &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert!(got == file, "joined bytes match, the replaced piece included");

    // Finished: the session and its pieces are gone, only the file itself is left.
    assert_eq!(complete(app, &admin, &id).await.0, StatusCode::NOT_FOUND);
    assert_eq!(put(app, &admin, &id, "0", piece(0)).await, StatusCode::NOT_FOUND);
    let left = files_under(&local.dir);
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(!left[0].contains("_parts"), "{left:?}");
}

#[tokio::test]
async fn gaps_wrong_sizes_and_limits_are_refused() {
    let local = local().await;
    let app = &local.app;
    let admin = login(app, "admin").await;
    let req =
        |size: usize, chunk: usize| json!({"name": "a.zip", "size": size, "chunk_size": chunk, "fingerprint": "f"});

    // Start: chunk size between 64 KiB and 16 MiB, a non-empty file within the upload limit.
    assert_eq!(start(app, &admin, req(PIECE * 2, PIECE - 1)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(start(app, &admin, req(PIECE * 2, 16 * 1024 * 1024 + 1)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(start(app, &admin, req(0, PIECE)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(start(app, &admin, req(1024 * 1024 + 1, PIECE)).await.0, StatusCode::BAD_REQUEST, "over 1 MB");
    let (status, body) =
        start(app, &admin, json!({"name": "x.html", "size": 10, "chunk_size": PIECE, "fingerprint": "f"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = start(
        app,
        &admin,
        json!({"name": "a.zip", "size": 10, "chunk_size": PIECE, "fingerprint": "f", "category_id": 999_999}),
    )
    .await;
    assert!(status.is_client_error(), "unknown category: {status}");

    let size = 2 * PIECE + 10;
    let (_, s) = start(app, &admin, req(size, PIECE)).await;
    let id = s["data"]["upload_id"].as_str().unwrap().to_owned();
    // Every piece but the last is exactly chunk_size; the last is the remainder.
    assert_eq!(put(app, &admin, &id, "0", vec![1; PIECE - 1]).await, StatusCode::BAD_REQUEST);
    assert_eq!(put(app, &admin, &id, "0", vec![1; PIECE + 1]).await, StatusCode::BAD_REQUEST);
    assert_eq!(put(app, &admin, &id, "2", vec![1; PIECE]).await, StatusCode::BAD_REQUEST);
    assert_eq!(put(app, &admin, &id, "2", vec![1; 10]).await, StatusCode::OK);
    assert_eq!(put(app, &admin, &id, "3", vec![1; 10]).await, StatusCode::BAD_REQUEST, "past the last piece");
    assert_eq!(put(app, &admin, &id, "-1", vec![1; 10]).await, StatusCode::BAD_REQUEST);
    assert_eq!(put(app, &admin, &id, "x", vec![1; 10]).await, StatusCode::BAD_REQUEST);
    // More than 16 MiB in one request is cut off before it reaches the handler.
    assert_eq!(put(app, &admin, &id, "0", vec![1; 16 * 1024 * 1024 + 1]).await, StatusCode::PAYLOAD_TOO_LARGE);

    let (status, body) = complete(app, &admin, &id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["msg"].as_str().unwrap().contains("[0, 1]"), "names the missing pieces: {body}");
    assert_eq!(put(app, &admin, &id, "0", vec![1; PIECE]).await, StatusCode::OK);
    assert_eq!(complete(app, &admin, &id).await.0, StatusCode::BAD_REQUEST, "piece 1 still missing");

    assert_eq!(put(app, &admin, &id, "1", vec![1; PIECE]).await, StatusCode::OK);
    let (status, done) = complete(app, &admin, &id).await;
    assert_eq!((status, done["data"]["size"].as_u64()), (StatusCode::OK, Some(size as u64)), "{done}");
}

/// The upload limit can drop (System Settings) while pieces come in: joining then refuses the
/// file and keeps nothing of it.
#[tokio::test]
async fn joining_checks_the_limit_in_force() {
    let local = local().await;
    let app = &local.app;
    let admin = login(app, "admin").await;
    let (_, cfg) = call(app, Method::GET, "/api/system/config", Some(&admin), None).await;
    let mut cfg = cfg["data"].clone();
    cfg["upload_max_mb"] = json!(2);
    assert_eq!(call(app, Method::PUT, "/api/system/config", Some(&admin), Some(cfg.clone())).await.0, StatusCode::OK);
    let size = 1024 * 1024 + 10;
    let (status, s) =
        start(app, &admin, json!({"name": "a.zip", "size": size, "chunk_size": 1024 * 1024, "fingerprint": "f"})).await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let id = s["data"]["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(put(app, &admin, &id, "0", vec![1; 1024 * 1024]).await, StatusCode::OK);
    assert_eq!(put(app, &admin, &id, "1", vec![1; 10]).await, StatusCode::OK);
    cfg["upload_max_mb"] = json!(1);
    assert_eq!(call(app, Method::PUT, "/api/system/config", Some(&admin), Some(cfg)).await.0, StatusCode::OK);
    let (status, body) = complete(app, &admin, &id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (_, list) = call(app, Method::GET, "/api/files", Some(&admin), None).await;
    assert_eq!(list["data"]["total"], 0, "nothing recorded");
    assert!(
        files_under(&local.dir).iter().all(|f| f.contains("_parts")),
        "no half-written file: {:?}",
        files_under(&local.dir)
    );
}

#[tokio::test]
async fn uploads_belong_to_their_uploader() {
    let local = local().await;
    let app = &local.app;
    let admin = login(app, "admin").await;
    let (status, s) =
        start(app, &admin, json!({"name": "a.zip", "size": 10, "chunk_size": PIECE, "fingerprint": "f"})).await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let id = s["data"]["upload_id"].as_str().unwrap().to_owned();
    assert_eq!(put(app, &admin, &id, "0", vec![7; 10]).await, StatusCode::OK);

    // Someone else's upload looks like no upload at all, even to another administrator.
    let admin_role = role_id(app, &admin, "admin").await;
    let other = json!({"username": "admin2", "password": "12345678", "nickname": "Other", "role_ids": [admin_role]});
    let (status, body) = call(app, Method::POST, "/api/users", Some(&admin), Some(other)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let other = login(app, "admin2").await;
    assert_eq!(put(app, &other, &id, "0", vec![9; 10]).await, StatusCode::NOT_FOUND);
    assert_eq!(complete(app, &other, &id).await.0, StatusCode::NOT_FOUND);
    let (status, _) = call(app, Method::DELETE, &format!("/api/files/chunked/{id}"), Some(&other), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // The same file and fingerprint from them is a separate upload.
    let (_, theirs) =
        start(app, &other, json!({"name": "a.zip", "size": 10, "chunk_size": PIECE, "fingerprint": "f"})).await;
    assert_ne!(theirs["data"]["upload_id"], id.as_str());
    assert_eq!(theirs["data"]["received"], json!([]));
    call(
        app,
        Method::DELETE,
        &format!("/api/files/chunked/{}", theirs["data"]["upload_id"].as_str().unwrap()),
        Some(&other),
        None,
    )
    .await;
    // Without the file permissions there is no way in at all.
    let demo = login(app, "demo").await;
    assert_eq!(put(app, &demo, &id, "0", vec![9; 10]).await, StatusCode::FORBIDDEN);

    // Abort drops the pieces; the upload is gone after that.
    let (status, _) = call(app, Method::DELETE, &format!("/api/files/chunked/{id}"), Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(put(app, &admin, &id, "0", vec![7; 10]).await, StatusCode::NOT_FOUND);
    assert_eq!(complete(app, &admin, &id).await.0, StatusCode::NOT_FOUND);
    assert!(files_under(&local.dir).is_empty(), "{:?}", files_under(&local.dir));
}

#[tokio::test]
async fn ids_and_names_cannot_leave_the_upload_area() {
    let local = local().await;
    let app = &local.app;
    let admin = login(app, "admin").await;
    // A file the server must never read, write or delete through an upload id.
    let outside = local.dir.parent().unwrap().join(format!("rusteck-victim-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("meta.json"), br#"{"uploader":1,"name":"x.zip","size":1,"chunk_size":65536}"#).unwrap();
    let victim = outside.file_name().unwrap().to_str().unwrap().to_owned();

    for id in [
        "..",
        "..%2F..%2Fetc",
        "%2E%2E",
        &format!("..%2F..%2F{victim}"),
        &format!("..%5C{victim}"),
        "u1-0000000000000000%2F..",
        "a.b",
        &"a".repeat(41),
    ] {
        assert_eq!(put(app, &admin, id, "0", vec![1]).await, StatusCode::NOT_FOUND, "put {id}");
        assert_eq!(complete(app, &admin, id).await.0, StatusCode::NOT_FOUND, "complete {id}");
        let (status, _) = call(app, Method::DELETE, &format!("/api/files/chunked/{id}"), Some(&admin), None).await;
        assert!(matches!(status, StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED), "abort {id}: {status}");
    }
    assert!(outside.join("meta.json").exists(), "nothing outside was touched");
    let _ = std::fs::remove_dir_all(&outside);

    // A name with a path keeps only its last part, both for display and on disk.
    let (status, s) = start(
        app,
        &admin,
        json!({"name": "../../../../etc/cron.d/evil.txt", "size": 5, "chunk_size": PIECE, "fingerprint": "p"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let id = s["data"]["upload_id"].as_str().unwrap().to_owned();
    assert!(id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'), "{id}");
    assert_eq!(put(app, &admin, &id, "0", b"hello".to_vec()).await, StatusCode::OK);
    let (status, done) = complete(app, &admin, &id).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["data"]["name"], "evil.txt");
    let url = done["data"]["url"].as_str().unwrap();
    assert!(url.starts_with("/uploads/") && !url.contains(".."), "{url}");
    for f in files_under(&local.dir) {
        assert!(!f.contains("..") && !f.contains("cron"), "{f}");
    }
}
