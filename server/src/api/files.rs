use axum::{
    Json,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
};
use chrono::{DateTime, Datelike, FixedOffset, Utc};
use futures::StreamExt;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    Set,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData};
use crate::{
    entity::{file, file_category, user},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
    storage::{self, Storage},
};

const MAX_FILES_PER_UPLOAD: usize = 20;

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_files, upload_files, delete_files))
        .routes(routes!(rename_file))
        .routes(routes!(move_files))
        // The size limit is checked while streaming, so it can change at runtime.
        .layer(DefaultBodyLimit::disable())
}

/// For any signed-in user.
pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(upload_avatar)).layer(DefaultBodyLimit::disable())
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
    pub category_id: Option<i64>,
    pub created_at: DateTime<FixedOffset>,
}

impl FileVo {
    pub(super) fn new(f: file::Model, uploader: Option<String>, storage: &Storage) -> Self {
        Self {
            id: f.id,
            url: storage.url(&f.path),
            name: f.name,
            ext: f.ext,
            kind: f.kind,
            mime: f.mime,
            size: f.size,
            uploader,
            category_id: f.category_id,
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
    /// A category id (its subcategories included), or `none` for uncategorised files.
    pub category: Option<String>,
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
        query = query.filter(file::Column::Name.like(super::like_contains(kw)));
    }
    if let Some(kind) = q.kind.as_deref().filter(|k| !k.is_empty()) {
        query = query.filter(file::Column::Kind.eq(kind));
    }
    match q.category.as_deref().filter(|c| !c.is_empty()) {
        None => {}
        Some("none") => query = query.filter(file::Column::CategoryId.is_null()),
        Some(id) => {
            let id: i64 = id.parse().map_err(|_| AppError::bad_request("category must be an id or `none`"))?;
            let all = file_category::Entity::find().all(&state.db).await?;
            query = query.filter(file::Column::CategoryId.is_in(super::file_categories::subtree(&all, id)));
        }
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
            FileVo::new(f, uploader, &state.storage)
        })
        .collect();
    ok(PageData { list, total, page, page_size })
}

/// What a new upload will be stored as. `only` limits the accepted kind.
pub(super) struct Planned {
    pub(super) name: String,
    ext: String,
    kind: &'static str,
    relative: String,
}

pub(super) fn plan(client_name: &str, only: Option<&str>) -> Result<Planned, AppError> {
    let name = storage::display_name(client_name);
    let ext = storage::extension(&name);
    let kind =
        storage::kind_of(&ext).ok_or_else(|| AppError::bad_request(format!("file type .{ext} is not allowed")))?;
    if only.is_some_and(|o| o != kind) {
        return Err(AppError::bad_request("only images are allowed"));
    }
    let now = Utc::now();
    let relative = format!("{}/{:02}/{}.{ext}", now.year(), now.month(), uuid::Uuid::new_v4().simple());
    Ok(Planned { name, ext, kind, relative })
}

fn too_large(state: &AppState, name: &str) -> AppError {
    AppError::bad_request(format!("{name} is larger than {} MB", state.storage.max_bytes() / 1024 / 1024))
}

/// Writes a file from its pieces, then records it; nothing is kept if any step fails.
pub(super) async fn save(
    state: &AppState,
    uploader: i64,
    category_id: Option<i64>,
    planned: Planned,
    mut pieces: impl futures::Stream<Item = Result<bytes::Bytes, AppError>> + Unpin + Send,
) -> Result<file::Model, AppError> {
    let mut out = state.storage.create(&planned.relative).await.map_err(AppError::internal)?;
    let written: Result<(), AppError> = async {
        while let Some(chunk) = pieces.next().await.transpose()? {
            if out.size + chunk.len() > state.storage.max_bytes() {
                return Err(too_large(state, &planned.name));
            }
            out.push(chunk).await.map_err(AppError::internal)?;
        }
        if out.size == 0 {
            return Err(AppError::bad_request(format!("{} is empty", planned.name)));
        }
        Ok(())
    }
    .await;
    if let Err(e) = written {
        out.abort().await;
        return Err(e);
    }
    let size = out.size;
    out.finish().await.map_err(AppError::internal)?;
    let saved = file::ActiveModel {
        name: Set(planned.name),
        path: Set(planned.relative.clone()),
        mime: Set(storage::mime_of(&planned.ext).into()),
        ext: Set(planned.ext),
        kind: Set(planned.kind.into()),
        size: Set(size as i64),
        uploader_id: Set(Some(uploader)),
        category_id: Set(category_id),
        created_at: Set(Utc::now().into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await;
    match saved {
        Ok(model) => Ok(model),
        Err(e) => {
            let _ = state.storage.delete(&planned.relative).await;
            Err(e.into())
        }
    }
}

/// Streams one multipart field into storage and records it.
async fn store(
    state: &AppState,
    uploader: i64,
    field: axum::extract::multipart::Field<'_>,
    only: Option<&str>,
    category_id: Option<i64>,
) -> Result<file::Model, AppError> {
    let planned = plan(field.file_name().unwrap_or("file"), only)?;
    save(state, uploader, category_id, planned, field.map(|r| r.map_err(|e| AppError::bad_request(e.body_text()))))
        .await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UploadQuery {
    /// The category the files go into.
    pub category_id: Option<i64>,
}

/// Upload files (multipart, field `file`, repeatable)
#[utoipa::path(post, path = "/files", tag = "files", params(UploadQuery), security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", content = String),
    responses((status = 200, body = Vec<FileVo>)))]
async fn upload_files(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<UploadQuery>,
    mut form: Multipart,
) -> ApiResult<Vec<FileVo>> {
    super::file_categories::ensure_exists(&state, q.category_id).await?;
    let mut saved = Vec::new();
    while let Some(field) = form.next_field().await.map_err(|e| AppError::bad_request(e.body_text()))? {
        if field.name() != Some("file") {
            continue;
        }
        if saved.len() >= MAX_FILES_PER_UPLOAD {
            return Err(AppError::bad_request(format!("at most {MAX_FILES_PER_UPLOAD} files per upload")));
        }
        let f = store(&state, current.id, field, None, q.category_id).await?;
        saved.push(FileVo::new(f, Some(current.username.clone()), &state.storage));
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
            let f = store(&state, current.id, field, Some("image"), None).await?;
            let url = state.storage.url(&f.path);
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
async fn rename_file(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<RenameReq>,
) -> ApiResult<()> {
    let name = storage::display_name(&req.name);
    let mut ids = visible_ids(&state, &current, vec![id]).await?;
    let f = match ids.pop() {
        Some(id) => file::Entity::find_by_id(id).one(&state.db).await?,
        None => None,
    }
    .ok_or_else(|| AppError::not_found("file"))?;
    let mut am = f.into_active_model();
    am.name = Set(name);
    am.update(&state.db).await?;
    ok_empty()
}

#[derive(Deserialize, ToSchema)]
pub struct MoveReq {
    pub ids: Vec<i64>,
    /// `null` to uncategorise.
    pub category_id: Option<i64>,
}

/// Move files to a category
#[utoipa::path(put, path = "/files/category", tag = "files", request_body = MoveReq, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn move_files(State(state): State<AppState>, current: CurrentUser, Json(req): Json<MoveReq>) -> ApiResult<u64> {
    super::file_categories::ensure_exists(&state, req.category_id).await?;
    let ids = visible_ids(&state, &current, req.ids).await?;
    let res = file::Entity::update_many()
        .col_expr(file::Column::CategoryId, sea_orm::sea_query::Expr::value(req.category_id))
        .filter(file::Column::Id.is_in(ids))
        .exec(&state.db)
        .await?;
    ok(res.rows_affected)
}

/// Delete files, from disk too
#[utoipa::path(delete, path = "/files", tag = "files", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn delete_files(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(body): Json<IdsBody>,
) -> ApiResult<u64> {
    let ids = visible_ids(&state, &current, body.ids).await?;
    let files = file::Entity::find().filter(file::Column::Id.is_in(ids)).all(&state.db).await?;
    let ids: Vec<i64> = files.iter().map(|f| f.id).collect();
    let res = file::Entity::delete_many().filter(file::Column::Id.is_in(ids)).exec(&state.db).await?;
    for f in files {
        if let Err(e) = state.storage.delete(&f.path).await {
            tracing::warn!(path = %f.path, error = %e, "could not remove uploaded file");
        }
    }
    ok(res.rows_affected)
}

/// Of `ids`, the files the caller may see (uploaded by a user in their data scope and tenant).
async fn visible_ids(state: &AppState, current: &CurrentUser, ids: Vec<i64>) -> Result<Vec<i64>, AppError> {
    let Some(users) = crate::datascope::visible_users(&state.db, current).await? else { return Ok(ids) };
    Ok(file::Entity::find()
        .filter(file::Column::Id.is_in(ids))
        .filter(file::Column::UploaderId.is_in(users))
        .select_only()
        .column(file::Column::Id)
        .into_tuple()
        .all(&state.db)
        .await?)
}
