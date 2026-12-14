use axum::{
    Json,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
};
use chrono::{DateTime, Datelike, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, Set,
};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData};
use crate::{
    entity::{file, user},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
    storage::{self, PUBLIC_PREFIX},
};

/// Room for multipart framing around a file of the largest allowed size.
const MULTIPART_OVERHEAD: usize = 64 * 1024;

pub fn routes(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_files, upload_files, delete_files))
        .routes(routes!(rename_file))
        .layer(DefaultBodyLimit::max(state.storage.max_bytes * 8 + MULTIPART_OVERHEAD))
}

/// For any signed-in user.
pub fn session_routes(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(upload_avatar))
        .layer(DefaultBodyLimit::max(state.storage.max_bytes + MULTIPART_OVERHEAD))
}

#[derive(Serialize, ToSchema)]
pub struct FileVo {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub ext: String,
    pub kind: String,
    pub mime: String,
    pub size: i64,
    pub uploader: Option<String>,
    pub created_at: DateTime<FixedOffset>,
}

fn url_of(path: &str) -> String {
    format!("{PUBLIC_PREFIX}/{path}")
}

impl FileVo {
    fn new(f: file::Model, uploader: Option<String>) -> Self {
        Self {
            id: f.id,
            url: url_of(&f.path),
            name: f.name,
            ext: f.ext,
            kind: f.kind,
            mime: f.mime,
            size: f.size,
            uploader,
            created_at: f.created_at,
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FileQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub keyword: Option<String>,
    /// `image`, `document`, `video`, `audio` or `archive`.
    pub kind: Option<String>,
}

/// List files
#[utoipa::path(get, path = "/files", tag = "files", params(FileQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<FileVo>)))]
async fn list_files(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<FileQuery>,
) -> ApiResult<PageData<FileVo>> {
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(24).clamp(1, 200);
    let mut query = file::Entity::find().order_by_desc(file::Column::Id);
    if let Some(visible) = crate::datascope::visible_users(&state.db, &current).await? {
        query = query.filter(file::Column::UploaderId.is_in(visible));
    }
    if let Some(kw) = q.keyword.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        query = query.filter(file::Column::Name.like(format!("%{kw}%")));
    }
    if let Some(kind) = q.kind.as_deref().filter(|k| !k.is_empty()) {
        query = query.filter(file::Column::Kind.eq(kind));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let files = paginator.fetch_page(page - 1).await?;
    let uploader_ids: Vec<i64> = files.iter().filter_map(|f| f.uploader_id).collect();
    let names: std::collections::HashMap<i64, String> = user::Entity::find()
        .filter(user::Column::Id.is_in(uploader_ids))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|u| (u.id, u.username))
        .collect();
    let list = files
        .into_iter()
        .map(|f| {
            let uploader = f.uploader_id.and_then(|id| names.get(&id).cloned());
            FileVo::new(f, uploader)
        })
        .collect();
    ok(PageData { list, total, page, page_size })
}

/// Streams one multipart field to disk and records it. `only` limits the accepted kind.
async fn store(
    state: &AppState,
    uploader: i64,
    mut field: axum::extract::multipart::Field<'_>,
    only: Option<&str>,
) -> Result<file::Model, AppError> {
    let name = storage::display_name(field.file_name().unwrap_or("file"));
    let ext = storage::extension(&name);
    let kind =
        storage::kind_of(&ext).ok_or_else(|| AppError::bad_request(format!("file type .{ext} is not allowed")))?;
    if only.is_some_and(|o| o != kind) {
        return Err(AppError::bad_request("only images are allowed"));
    }
    let mime = mime_guess(&ext);
    let now = Utc::now();
    let relative = format!("{}/{:02}/{}.{ext}", now.year(), now.month(), uuid::Uuid::new_v4().simple());
    let target = state.storage.resolve(&relative).ok_or_else(|| AppError::bad_request("bad path"))?;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(AppError::internal)?;
    }
    let mut out = tokio::fs::File::create(&target).await.map_err(AppError::internal)?;
    let mut size = 0usize;
    let result: Result<(), AppError> = async {
        while let Some(chunk) = field.chunk().await.map_err(|e| AppError::bad_request(e.body_text()))? {
            size += chunk.len();
            if size > state.storage.max_bytes {
                return Err(AppError::bad_request(format!(
                    "{name} is larger than {} MB",
                    state.storage.max_bytes / 1024 / 1024
                )));
            }
            out.write_all(&chunk).await.map_err(AppError::internal)?;
        }
        out.flush().await.map_err(AppError::internal)
    }
    .await;
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&target).await;
        return Err(e);
    }
    if size == 0 {
        let _ = tokio::fs::remove_file(&target).await;
        return Err(AppError::bad_request(format!("{name} is empty")));
    }
    let saved = file::ActiveModel {
        name: Set(name),
        path: Set(relative),
        ext: Set(ext),
        kind: Set(kind.into()),
        mime: Set(mime.into()),
        size: Set(size as i64),
        uploader_id: Set(Some(uploader)),
        created_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await;
    match saved {
        Ok(model) => Ok(model),
        Err(e) => {
            let _ = tokio::fs::remove_file(&target).await;
            Err(e.into())
        }
    }
}

fn mime_guess(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain",
        "csv" => "text/csv",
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

/// Upload files (multipart, field `file`, repeatable)
#[utoipa::path(post, path = "/files", tag = "files", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", content = String),
    responses((status = 200, body = Vec<FileVo>)))]
async fn upload_files(
    State(state): State<AppState>,
    current: CurrentUser,
    mut form: Multipart,
) -> ApiResult<Vec<FileVo>> {
    let mut saved = Vec::new();
    while let Some(field) = form.next_field().await.map_err(|e| AppError::bad_request(e.body_text()))? {
        if field.name() != Some("file") {
            continue;
        }
        let f = store(&state, current.id, field, None).await?;
        saved.push(FileVo::new(f, Some(current.username.clone())));
    }
    if saved.is_empty() {
        return Err(AppError::bad_request("no file in the request"));
    }
    ok(saved)
}

/// Upload own avatar (an image); returns its URL
#[utoipa::path(post, path = "/auth/avatar", tag = "auth", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", content = String),
    responses((status = 200, body = String)))]
async fn upload_avatar(State(state): State<AppState>, current: CurrentUser, mut form: Multipart) -> ApiResult<String> {
    while let Some(field) = form.next_field().await.map_err(|e| AppError::bad_request(e.body_text()))? {
        if field.name() == Some("file") {
            let f = store(&state, current.id, field, Some("image")).await?;
            let url = url_of(&f.path);
            let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
            let mut am = u.into_active_model();
            am.avatar = Set(Some(url.clone()));
            am.updated_at = Set(Utc::now().into());
            am.update(&state.db).await?;
            return ok(url);
        }
    }
    Err(AppError::bad_request("no file in the request"))
}

#[derive(Deserialize, ToSchema)]
pub struct RenameReq {
    pub name: String,
}

/// Rename a file (display name only)
#[utoipa::path(put, path = "/files/{id}", tag = "files", request_body = RenameReq, security(("bearer" = [])))]
async fn rename_file(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<RenameReq>) -> ApiResult<()> {
    let name = storage::display_name(&req.name);
    let f = file::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("file"))?;
    let mut am = f.into_active_model();
    am.name = Set(name);
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete files, from disk too
#[utoipa::path(delete, path = "/files", tag = "files", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn delete_files(State(state): State<AppState>, Json(body): Json<IdsBody>) -> ApiResult<u64> {
    let files = file::Entity::find().filter(file::Column::Id.is_in(body.ids)).all(&state.db).await?;
    let ids: Vec<i64> = files.iter().map(|f| f.id).collect();
    let res = file::Entity::delete_many().filter(file::Column::Id.is_in(ids)).exec(&state.db).await?;
    for f in files {
        if let Some(path) = state.storage.resolve(&f.path)
            && let Err(e) = tokio::fs::remove_file(&path).await
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(path = %path.display(), error = %e, "could not remove uploaded file");
        }
    }
    ok(res.rows_affected)
}
