//! Resumable uploads for large files: the client sends a file in numbered pieces, may stop and
//! pick up where it left off (same fingerprint), and finishes with `complete`. Pieces wait in the
//! storage's parts area (in the bucket for S3, so any instance can take the next piece) and are
//! dropped after a day.

use std::{
    hash::{Hash, Hasher},
    time::Duration,
};

use axum::{
    Json,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
};
use sea_orm::EntityTrait;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::files::{FileVo, plan, save};
use crate::entity::file_category;
use crate::{
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub const MIN_CHUNK: u64 = 64 * 1024;
pub const MAX_CHUNK: u64 = 16 * 1024 * 1024;
const META: &str = "meta.json";
const STALE_AFTER: Duration = Duration::from_secs(24 * 3600);

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(start))
        .routes(routes!(put_chunk))
        .routes(routes!(complete, abort))
        .layer(DefaultBodyLimit::max(MAX_CHUNK as usize))
}

#[derive(Deserialize, ToSchema)]
pub struct StartReq {
    pub name: String,
    pub size: u64,
    pub chunk_size: u64,
    /// Anything that identifies the file on the client (name, size, modified time); the same
    /// value resumes an unfinished upload.
    pub fingerprint: String,
    /// The category the file goes into.
    #[serde(default)]
    pub category_id: Option<i64>,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct Session {
    pub upload_id: String,
    pub chunk_size: u64,
    pub chunks: u64,
    /// Pieces the server already has, so a resumed upload can skip them.
    pub received: Vec<u64>,
}

#[derive(Serialize, Deserialize)]
struct Meta {
    uploader: i64,
    name: String,
    size: u64,
    chunk_size: u64,
    #[serde(default)]
    category_id: Option<i64>,
}

impl Meta {
    fn chunks(&self) -> u64 {
        self.size.div_ceil(self.chunk_size)
    }

    /// Exact length piece `index` must have.
    fn len_of(&self, index: u64) -> u64 {
        if index + 1 == self.chunks() { self.size - index * self.chunk_size } else { self.chunk_size }
    }
}

/// Checks an upload id: ids are made here, so anything else is refused before it reaches storage.
fn check_id(id: &str) -> Result<(), AppError> {
    if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err(AppError::not_found("upload"));
    }
    Ok(())
}

async fn load(state: &AppState, id: &str, uploader: i64) -> Result<Meta, AppError> {
    check_id(id)?;
    let raw = state.storage.get_part(id, META).await.map_err(AppError::internal)?;
    let meta: Meta =
        serde_json::from_slice(&raw.ok_or_else(|| AppError::not_found("upload"))?).map_err(AppError::internal)?;
    if meta.uploader != uploader {
        return Err(AppError::not_found("upload"));
    }
    Ok(meta)
}

async fn received(state: &AppState, id: &str) -> Result<Vec<u64>, AppError> {
    let names = state.storage.list_parts(id).await.map_err(AppError::internal)?;
    let mut found: Vec<u64> = names.iter().filter_map(|n| n.parse().ok()).collect();
    found.sort_unstable();
    Ok(found)
}

/// Drops unfinished uploads nobody touched for a day; at most once an hour across instances.
async fn sweep(state: &AppState) {
    if !state.kv.claim("chunked:sweep", Duration::from_secs(3600)).await.unwrap_or(false) {
        return;
    }
    if let Err(e) = state.storage.sweep_parts(STALE_AFTER).await {
        tracing::warn!(error = %e, "could not sweep unfinished uploads");
    }
}

/// Start (or resume) a chunked upload
#[utoipa::path(post, path = "/files/chunked", tag = "files", request_body = StartReq, security(("bearer" = [])),
    responses((status = 200, body = Session)))]
async fn start(State(state): State<AppState>, current: CurrentUser, Json(req): Json<StartReq>) -> ApiResult<Session> {
    let planned = plan(&req.name, None)?;
    if !(MIN_CHUNK..=MAX_CHUNK).contains(&req.chunk_size) {
        return Err(AppError::bad_request(format!("chunk_size must be {MIN_CHUNK} to {MAX_CHUNK} bytes")));
    }
    if req.size == 0 {
        return Err(AppError::bad_request(format!("{} is empty", planned.name)));
    }
    if req.size > state.storage.max_bytes() as u64 {
        return Err(AppError::bad_request(format!(
            "{} is larger than {} MB",
            planned.name,
            state.storage.max_bytes() / 1024 / 1024
        )));
    }
    sweep(&state).await;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (current.id, &req.fingerprint, &planned.name, req.size, req.chunk_size).hash(&mut h);
    let upload_id = format!("u{}-{:016x}", current.id, h.finish());
    check_id(&upload_id)?;
    super::file_categories::ensure_exists(&state, req.category_id).await?;
    let meta = Meta {
        uploader: current.id,
        name: planned.name,
        size: req.size,
        chunk_size: req.chunk_size,
        category_id: req.category_id,
    };
    let bytes = Bytes::from(serde_json::to_vec(&meta).expect("serializes"));
    state.storage.put_part(&upload_id, META, bytes).await.map_err(AppError::internal)?;
    let received = received(&state, &upload_id).await?;
    ok(Session { upload_id, chunk_size: meta.chunk_size, chunks: meta.chunks(), received })
}

/// Upload piece `index` (raw bytes; every piece is `chunk_size` long except the last)
#[utoipa::path(put, path = "/files/chunked/{id}/{index}", tag = "files", security(("bearer" = [])),
    request_body(content_type = "application/octet-stream", content = String))]
async fn put_chunk(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((id, index)): Path<(String, u64)>,
    body: Bytes,
) -> ApiResult<()> {
    let meta = load(&state, &id, current.id).await?;
    if index >= meta.chunks() {
        return Err(AppError::bad_request(format!("piece {index} is out of range")));
    }
    if body.len() as u64 != meta.len_of(index) {
        return Err(AppError::bad_request(format!("piece {index} must be {} bytes", meta.len_of(index))));
    }
    // A put is atomic: a piece is either whole or absent.
    state.storage.put_part(&id, &index.to_string(), body).await.map_err(AppError::internal)?;
    ok_empty()
}

/// Join the pieces into a library file
#[utoipa::path(post, path = "/files/chunked/{id}/complete", tag = "files", security(("bearer" = [])),
    responses((status = 200, body = FileVo)))]
async fn complete(State(state): State<AppState>, current: CurrentUser, Path(id): Path<String>) -> ApiResult<FileVo> {
    let meta = load(&state, &id, current.id).await?;
    let have = received(&state, &id).await?;
    let missing: Vec<u64> = (0..meta.chunks()).filter(|i| have.binary_search(i).is_err()).take(10).collect();
    if !missing.is_empty() {
        return Err(AppError::bad_request(format!("pieces still missing: {missing:?}")));
    }
    let planned = plan(&meta.name, None)?;
    let pieces = futures::stream::iter(0..meta.chunks()).then(|i| {
        let (storage, id) = (state.storage.clone(), id.clone());
        async move {
            match storage.get_part(&id, &i.to_string()).await {
                Ok(Some(bytes)) => Ok(bytes),
                Ok(None) => Err(AppError::bad_request(format!("piece {i} is gone"))),
                Err(e) => Err(AppError::internal(e)),
            }
        }
    });
    // The category may have gone while the pieces were coming in.
    let category_id = match meta.category_id {
        Some(id) => file_category::Entity::find_by_id(id).one(&state.db).await?.map(|c| c.id),
        None => None,
    };
    let saved = save(&state, current.id, category_id, planned, Box::pin(pieces)).await?;
    if let Err(e) = state.storage.remove_parts(&id).await {
        tracing::warn!(error = %e, "could not remove the pieces of a finished upload");
    }
    ok(FileVo::new(saved, Some(current.username.clone()), &state.storage))
}

/// Give up on a chunked upload
#[utoipa::path(delete, path = "/files/chunked/{id}", tag = "files", security(("bearer" = [])))]
async fn abort(State(state): State<AppState>, current: CurrentUser, Path(id): Path<String>) -> ApiResult<()> {
    load(&state, &id, current.id).await?;
    state.storage.remove_parts(&id).await.map_err(AppError::internal)?;
    ok_empty()
}

use futures::StreamExt as _;
