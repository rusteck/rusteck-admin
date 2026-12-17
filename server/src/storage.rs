//! Where uploads are kept: a local directory, or any S3-compatible bucket (AWS S3, MinIO,
//! Cloudflare R2, Aliyun OSS, Tencent COS…). Files are served at [`PUBLIC_PREFIX`], or straight
//! from the bucket when it has a public URL.

use std::{
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use object_store::{ObjectStore, ObjectStoreExt, WriteMultipart, local::LocalFileSystem, path::Path as Key};

/// Where uploaded files are served from.
pub const PUBLIC_PREFIX: &str = "/uploads";

/// Key prefix of unfinished chunked uploads in a bucket; never served.
pub const PARTS_PREFIX: &str = "_parts";

#[derive(Clone, Debug)]
pub struct Storage {
    /// Directory files are written to, for local storage.
    pub dir: PathBuf,
    /// Unfinished chunked uploads, for local storage: `<dir>.parts`, beside (never inside) the
    /// served one. A bucket keeps them under [`PARTS_PREFIX`] instead, so every instance sees them.
    pub parts_dir: PathBuf,
    store: Arc<dyn ObjectStore>,
    /// Where unfinished chunked uploads go, and the key prefix inside it.
    parts: Arc<dyn ObjectStore>,
    parts_prefix: &'static str,
    /// Bucket base URL files are linked to directly, e.g. `https://cdn.example.com`.
    public_url: Option<Arc<str>>,
    /// `local` or `s3`.
    pub backend: &'static str,
    /// Largest accepted file, in bytes; changed at runtime by the system settings.
    max_bytes: Arc<AtomicUsize>,
}

impl Default for Storage {
    fn default() -> Self {
        Self::new(PathBuf::from("uploads"), 10 * 1024 * 1024)
    }
}

/// Settings for an S3-compatible bucket.
#[derive(Clone, Debug, Default)]
pub struct S3Config {
    pub bucket: String,
    pub region: String,
    /// Leave empty for AWS; set for MinIO, R2, OSS, COS and the like.
    pub endpoint: Option<String>,
    pub access_key_id: String,
    pub secret_access_key: String,
    /// `https://bucket.endpoint/` style addressing (OSS and COS need it).
    pub virtual_hosted: bool,
    pub public_url: Option<String>,
}

impl Storage {
    /// Files in a local directory.
    pub fn new(dir: PathBuf, max_bytes: usize) -> Self {
        let fs = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|_| LocalFileSystem::new_with_prefix(&dir).map_err(|e| e.to_string()))
            .unwrap_or_else(|e| panic!("cannot use upload directory {}: {e}", dir.display()));
        let mut storage = Self::with_store(dir, Arc::new(fs), "local", None, max_bytes);
        let parts = std::fs::create_dir_all(&storage.parts_dir)
            .map_err(|e| e.to_string())
            .and_then(|_| LocalFileSystem::new_with_prefix(&storage.parts_dir).map_err(|e| e.to_string()))
            .unwrap_or_else(|e| panic!("cannot use upload directory {}: {e}", storage.parts_dir.display()));
        storage.parts = Arc::new(parts);
        storage.parts_prefix = "";
        storage
    }

    /// Files in an S3-compatible bucket; `dir` is only used to place unfinished chunked uploads.
    pub fn s3(dir: PathBuf, config: &S3Config, max_bytes: usize) -> anyhow::Result<Self> {
        let mut b = object_store::aws::AmazonS3Builder::new()
            .with_bucket_name(&config.bucket)
            .with_region(&config.region)
            .with_access_key_id(&config.access_key_id)
            .with_secret_access_key(&config.secret_access_key)
            .with_virtual_hosted_style_request(config.virtual_hosted);
        if let Some(endpoint) = &config.endpoint {
            b = b.with_endpoint(endpoint).with_allow_http(endpoint.starts_with("http://"));
        }
        let public = config.public_url.as_deref().map(|u| u.trim_end_matches('/').to_owned());
        Ok(Self::with_store(dir, Arc::new(b.build()?), "s3", public, max_bytes))
    }

    /// Any object store; tests use an in-memory one.
    pub fn with_store(
        dir: PathBuf,
        store: Arc<dyn ObjectStore>,
        backend: &'static str,
        public_url: Option<String>,
        max_bytes: usize,
    ) -> Self {
        let mut parts = dir.clone().into_os_string();
        parts.push(".parts");
        Self {
            dir,
            parts_dir: parts.into(),
            parts: store.clone(),
            parts_prefix: PARTS_PREFIX,
            store,
            public_url: public_url.map(Arc::from),
            backend,
            max_bytes: Arc::new(max_bytes.into()),
        }
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes.load(Ordering::Relaxed)
    }

    pub fn set_max_bytes(&self, bytes: usize) {
        self.max_bytes.store(bytes, Ordering::Relaxed);
    }

    /// Local storage is served straight from disk; anything else goes through [`Storage::get`].
    pub fn local_dir(&self) -> Option<&Path> {
        (self.backend == "local").then_some(self.dir.as_path())
    }

    /// Link to a stored file.
    pub fn url(&self, key: &str) -> String {
        match &self.public_url {
            Some(base) => format!("{base}/{key}"),
            None => format!("{PUBLIC_PREFIX}/{key}"),
        }
    }

    fn key(relative: &str) -> Option<Key> {
        let path = Path::new(relative);
        if relative.is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_))) {
            return None;
        }
        Key::parse(relative).ok()
    }

    /// Starts writing a file; push its bytes, then [`Upload::finish`] or [`Upload::abort`].
    pub async fn create(&self, relative: &str) -> Result<Upload, object_store::Error> {
        let key = Self::key(relative)
            .ok_or_else(|| object_store::Error::Generic { store: "rusteck", source: "bad path".into() })?;
        let upload = self.store.put_multipart(&key).await?;
        Ok(Upload { writer: WriteMultipart::new(upload), size: 0 })
    }

    pub async fn get(&self, relative: &str) -> Result<object_store::GetResult, object_store::Error> {
        let key = Self::key(relative)
            .ok_or(object_store::Error::NotFound { path: relative.into(), source: "bad path".into() })?;
        self.store.get(&key).await
    }

    /// Removes a file; one already gone is not an error.
    pub async fn delete(&self, relative: &str) -> Result<(), object_store::Error> {
        let Some(key) = Self::key(relative) else { return Ok(()) };
        match self.store.delete(&key).await {
            Err(object_store::Error::NotFound { .. }) => Ok(()),
            other => other,
        }
    }
}

/// Pieces of unfinished chunked uploads, `<upload id>/<name>`. Ids and names are checked by the caller.
impl Storage {
    fn part_key(&self, id: &str, name: &str) -> Key {
        if self.parts_prefix.is_empty() {
            Key::from_iter([id, name])
        } else {
            Key::from_iter([self.parts_prefix, id, name])
        }
    }

    fn part_dir(&self, id: &str) -> Key {
        if self.parts_prefix.is_empty() { Key::from(id) } else { Key::from_iter([self.parts_prefix, id]) }
    }

    pub async fn put_part(&self, id: &str, name: &str, bytes: bytes::Bytes) -> Result<(), object_store::Error> {
        self.parts.put(&self.part_key(id, name), bytes.into()).await.map(|_| ())
    }

    /// `None` when the piece is not there.
    pub async fn get_part(&self, id: &str, name: &str) -> Result<Option<bytes::Bytes>, object_store::Error> {
        match self.parts.get(&self.part_key(id, name)).await {
            Ok(found) => found.bytes().await.map(Some),
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Names of the pieces stored for an upload.
    pub async fn list_parts(&self, id: &str) -> Result<Vec<String>, object_store::Error> {
        use futures::TryStreamExt;
        let dir = self.part_dir(id);
        let found: Vec<_> = self.parts.list(Some(&dir)).try_collect().await?;
        Ok(found.into_iter().filter_map(|m| m.location.filename().map(str::to_owned)).collect())
    }

    pub async fn remove_parts(&self, id: &str) -> Result<(), object_store::Error> {
        use futures::TryStreamExt;
        let dir = self.part_dir(id);
        let found: Vec<_> = self.parts.list(Some(&dir)).try_collect().await?;
        for m in found {
            match self.parts.delete(&m.location).await {
                Ok(()) | Err(object_store::Error::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Removes the pieces of uploads nobody touched for `max_age`.
    pub async fn sweep_parts(&self, max_age: std::time::Duration) -> Result<(), object_store::Error> {
        use futures::TryStreamExt;
        let prefix = (!self.parts_prefix.is_empty()).then(|| Key::from(self.parts_prefix));
        let all: Vec<_> = self.parts.list(prefix.as_ref()).try_collect().await?;
        let cutoff = chrono::Utc::now() - max_age;
        // An upload is stale when its newest piece is.
        let mut newest: std::collections::HashMap<String, chrono::DateTime<chrono::Utc>> = Default::default();
        for m in &all {
            let parts: Vec<_> = m.location.parts().collect();
            let Some(id) = parts.len().checked_sub(2).map(|i| parts[i].as_ref().to_owned()) else { continue };
            let entry = newest.entry(id).or_insert(m.last_modified);
            *entry = (*entry).max(m.last_modified);
        }
        for (id, at) in newest {
            if at < cutoff {
                self.remove_parts(&id).await?;
            }
        }
        Ok(())
    }
}

/// Serves a file from a bucket (local files are served straight from disk).
pub async fn serve(
    axum::extract::State(state): axum::extract::State<crate::state::AppState>,
    axum::extract::Path(key): axum::extract::Path<String>,
) -> axum::response::Response {
    use axum::{
        body::Body,
        http::{StatusCode, header},
        response::IntoResponse,
    };
    if key.split('/').next() == Some(PARTS_PREFIX) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match state.storage.get(&key).await {
        Ok(found) => {
            let size = found.meta.size;
            (
                [
                    (header::CONTENT_TYPE, mime_of(&extension(&key)).to_owned()),
                    (header::CONTENT_LENGTH, size.to_string()),
                    (header::CACHE_CONTROL, "public, max-age=86400".to_owned()),
                ],
                Body::from_stream(found.into_stream()),
            )
                .into_response()
        }
        Err(object_store::Error::NotFound { .. }) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::warn!(%key, error = %e, "could not read stored file");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}

/// A file being written.
pub struct Upload {
    writer: WriteMultipart,
    pub size: usize,
}

impl Upload {
    pub async fn push(&mut self, bytes: bytes::Bytes) -> Result<(), object_store::Error> {
        self.size += bytes.len();
        self.writer.wait_for_capacity(4).await?;
        self.writer.put(bytes);
        Ok(())
    }

    pub async fn finish(self) -> Result<(), object_store::Error> {
        self.writer.finish().await.map(|_| ())
    }

    pub async fn abort(self) {
        let _ = self.writer.abort().await;
    }
}

/// The library group a file extension belongs to, or `None` when it may not be uploaded.
///
/// Files are served from the app's own origin, so anything a browser would run (HTML, SVG,
/// scripts) is refused.
pub fn kind_of(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "ico" => "image",
        "pdf" | "txt" | "md" | "csv" | "json" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" => {
            "document"
        }
        "mp4" | "webm" | "mov" => "video",
        "mp3" | "wav" | "ogg" | "m4a" => "audio",
        "zip" | "gz" | "tgz" | "7z" | "rar" => "archive",
        _ => return None,
    })
}

/// Content type a stored file is served with.
pub fn mime_of(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "json" => "application/json",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Lower-case extension of a client-supplied file name.
pub fn extension(name: &str) -> String {
    Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

/// A client-supplied file name reduced to its last component, for display only.
pub fn display_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let base: String = base.chars().filter(|c| !c.is_control()).take(200).collect();
    if base.is_empty() { "file".into() } else { base }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_active_content_and_escapes() {
        assert_eq!(kind_of("png"), Some("image"));
        assert_eq!(kind_of("svg"), None);
        assert_eq!(kind_of("html"), None);
        assert_eq!(display_name("../../etc/passwd"), "passwd");
        assert_eq!(display_name("C:\\a\\b.png"), "b.png");
        assert!(Storage::key("2026/12/a.png").is_some());
        assert!(Storage::key("../a.png").is_none());
        assert!(Storage::key("/etc/passwd").is_none());
        assert!(Storage::key("").is_none());
    }
}
