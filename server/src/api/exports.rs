//! Spreadsheets made in the background: ask for one, get a notification when it is ready, and
//! download it for a day.
//!
//! The work is done by the ordinary `…/export` routes: the `export` task calls them through the
//! app as the user who asked, so filters, permissions and data scope are theirs, as of when it
//! runs. Any route ending in `/export`, a plugin's included, works without further code.

use std::time::Duration;

use axum::{
    Json,
    body::{Body, to_bytes},
    extract::{Path, State},
    http::{Request, header},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    Set, TransactionTrait, sea_query::Expr,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tower::ServiceExt;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    entity::{export, notification, user},
    error::{ApiResult, AppError, ok, ok_empty},
    excel::Xlsx,
    middleware::CurrentUser,
    notify::{self, Level, Message},
    queue::{Permanent, Push},
    state::AppState,
};

const PENDING: &str = "pending";
const DONE: &str = "done";
const FAILED: &str = "failed";
/// Name of the file within its private storage folder.
const FILE: &str = "file.xlsx";
/// Exports one user may have waiting.
const MAX_WAITING: u64 = 5;
const MAX_BYTES: usize = 200 * 1024 * 1024;
/// How long a file can be downloaded.
pub const KEEP: Duration = Duration::from_secs(24 * 3600);

pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list, create)).routes(routes!(get, remove)).routes(routes!(download))
}

#[derive(Serialize, ToSchema)]
pub struct ExportVo {
    pub id: i64,
    /// `pending`, `done` or `failed`.
    pub status: String,
    pub filename: Option<String>,
    pub size: i64,
    pub error: Option<String>,
    pub created_at: DateTime<FixedOffset>,
    pub finished_at: Option<DateTime<FixedOffset>>,
}

impl From<export::Model> for ExportVo {
    fn from(e: export::Model) -> Self {
        Self {
            id: e.id,
            status: e.status,
            filename: e.filename,
            size: e.size,
            error: e.error,
            created_at: e.created_at,
            finished_at: e.finished_at,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ExportReq {
    /// An export route without `/api`, e.g. `/users/export`.
    pub path: String,
    /// Its query parameters.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub query: Map<String, Value>,
}

impl ExportReq {
    fn uri(&self) -> Result<String, AppError> {
        let path = self.path.trim();
        let plain = path.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c));
        if !path.starts_with('/') || !path.ends_with("/export") || !plain || path.contains("..") {
            return Err(AppError::bad_request("path must be an export route, e.g. /users/export"));
        }
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in &self.query {
            match v {
                Value::Null => {}
                Value::String(s) if s.is_empty() => {}
                Value::String(s) => drop(query.append_pair(k, s)),
                other => drop(query.append_pair(k, &other.to_string())),
            }
        }
        let query = query.finish();
        Ok(if query.is_empty() { format!("/api{path}") } else { format!("/api{path}?{query}") })
    }
}

/// My exports, newest first
#[utoipa::path(get, path = "/exports", tag = "exports", security(("bearer" = [])),
    responses((status = 200, body = Vec<ExportVo>)))]
async fn list(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Vec<ExportVo>> {
    let mine = export::Entity::find()
        .filter(export::Column::UserId.eq(current.id))
        .order_by_desc(export::Column::Id)
        .limit(50)
        .all(&state.db)
        .await?;
    ok(mine.into_iter().map(Into::into).collect())
}

/// Export in the background; a notification says when it is ready
#[utoipa::path(post, path = "/exports", tag = "exports", request_body = ExportReq, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn create(State(state): State<AppState>, current: CurrentUser, Json(req): Json<ExportReq>) -> ApiResult<i64> {
    let uri = req.uri()?;
    let waiting = export::Entity::find()
        .filter(export::Column::UserId.eq(current.id))
        .filter(export::Column::Status.eq(PENDING))
        .count(&state.db)
        .await?;
    if waiting >= MAX_WAITING {
        return Err(AppError::TooManyRequests("too many exports are waiting; let one finish first".into()));
    }
    let txn = state.db.begin().await?;
    let row = export::ActiveModel {
        user_id: Set(current.id),
        uri: Set(uri),
        status: Set(PENDING.into()),
        size: Set(0),
        storage_id: Set(format!("export-{}", uuid::Uuid::new_v4().simple())),
        created_at: Set(Utc::now().into()),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    Push::new("export", &json!({"id": row.id})).by(current.id).insert(&state, &txn).await?;
    txn.commit().await?;
    state.queue.wake();
    ok(row.id)
}

async fn own(state: &AppState, current: &CurrentUser, id: i64) -> Result<export::Model, AppError> {
    export::Entity::find_by_id(id)
        .filter(export::Column::UserId.eq(current.id))
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::not_found("export"))
}

/// One of my exports
#[utoipa::path(get, path = "/exports/{id}", tag = "exports", security(("bearer" = [])),
    responses((status = 200, body = ExportVo)))]
async fn get(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<ExportVo> {
    ok(own(&state, &current, id).await?.into())
}

/// Delete one of my exports and its file
#[utoipa::path(delete, path = "/exports/{id}", tag = "exports", security(("bearer" = [])))]
async fn remove(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    let row = own(&state, &current, id).await?;
    state.storage.remove_parts(&row.storage_id).await.map_err(AppError::internal)?;
    export::Entity::delete_by_id(id).exec(&state.db).await?;
    ok_empty()
}

/// Download one of my exports (.xlsx)
#[utoipa::path(get, path = "/exports/{id}/download", tag = "exports", security(("bearer" = [])),
    responses((status = 200, description = "Spreadsheet", content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn download(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> Result<Xlsx, AppError> {
    let row = own(&state, &current, id).await?;
    if row.status != DONE {
        return Err(AppError::bad_request("the export is not ready"));
    }
    let bytes = state
        .storage
        .get_part(&row.storage_id, FILE)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(|| AppError::not_found("export file"))?;
    // Fetched: its notification has done its job.
    let read = notification::Entity::update_many()
        .col_expr(notification::Column::ReadAt, Expr::value(DateTime::<FixedOffset>::from(Utc::now())))
        .filter(notification::Column::UserId.eq(current.id))
        .filter(notification::Column::Subject.eq(subject(id)))
        .filter(notification::Column::ReadAt.is_null())
        .exec(&state.db)
        .await?;
    if read.rows_affected > 0 {
        notify::changed(&state, &[current.id]);
    }
    Ok(Xlsx { filename: row.filename.unwrap_or_else(|| "export.xlsx".into()), bytes: bytes.to_vec() })
}

fn subject(id: i64) -> String {
    format!("export:{id}")
}

async fn find(state: &AppState, args: &Value) -> anyhow::Result<(export::Model, user::Model)> {
    let gone = || Permanent("the export or its user is gone".into());
    let row =
        export::Entity::find_by_id(args["id"].as_i64().unwrap_or_default()).one(&state.db).await?.ok_or_else(gone)?;
    let owner = user::Entity::find_by_id(row.user_id).one(&state.db).await?.ok_or_else(gone)?;
    Ok((row, owner))
}

/// The `export` task.
pub async fn make(state: AppState, args: Value) -> anyhow::Result<String> {
    let (row, owner) = find(&state, &args).await?;
    if row.status == DONE {
        return Ok("already made".into());
    }
    let app = state.app.get().cloned().ok_or_else(|| anyhow::anyhow!("the server is still starting"))?;
    let token = state.jwt.issue_for(owner.id, &owner.username, owner.token_version, 900)?.token;
    let req = Request::get(&row.uri).header(header::AUTHORIZATION, format!("Bearer {token}")).body(Body::empty())?;
    let res = match app.oneshot(req).await {
        Ok(r) => r,
        Err(e) => match e {},
    };
    let status = res.status();
    let filename = res
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split("filename=\"").nth(1)?.split('"').next().map(str::to_owned));
    let bytes = to_bytes(res.into_body(), MAX_BYTES).await?;
    if !status.is_success() {
        let msg = serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| v["msg"].as_str().map(str::to_owned));
        let msg = msg.unwrap_or_else(|| status.to_string());
        // Not allowed or a bad filter stays so; a server error may pass.
        return Err(if status.is_client_error() { Permanent(msg).into() } else { anyhow::anyhow!(msg) });
    }
    let Some(filename) = filename else { return Err(Permanent("that route did not return a file".into()).into()) };
    let size = bytes.len();
    state.storage.put_part(&row.storage_id, FILE, bytes).await?;
    let id = row.id;
    let mut am = row.into_active_model();
    am.status = Set(DONE.into());
    am.filename = Set(Some(filename.clone()));
    am.size = Set(i64::try_from(size)?);
    am.error = Set(None);
    am.finished_at = Set(Some(Utc::now().into()));
    am.update(&state.db).await?;
    let message = Message::new("Export ready").level(Level::Success).body(filename.clone()).subject(subject(id));
    notify::send(&state, &[owner.id], message).await?;
    Ok(format!("{filename}, {size} bytes"))
}

/// Tells the user their export was given up.
pub async fn failed(state: AppState, args: Value, error: String) {
    let done = async {
        let (row, owner) = find(&state, &args).await?;
        let id = row.id;
        let mut am = row.into_active_model();
        am.status = Set(FAILED.into());
        am.error = Set(Some(error.clone()));
        am.finished_at = Set(Some(Utc::now().into()));
        am.update(&state.db).await?;
        let message = Message::new("Export failed").level(Level::Error).body(error.clone()).subject(subject(id));
        notify::send(&state, &[owner.id], message).await?;
        anyhow::Ok(())
    };
    if let Err(e) = done.await {
        tracing::warn!(error = %e, "could not record a failed export");
    }
}

/// Deletes exports older than [`KEEP`], files included.
pub async fn sweep(state: &AppState) -> anyhow::Result<usize> {
    let old = export::Entity::find()
        .filter(export::Column::CreatedAt.lt(Utc::now() - KEEP))
        .limit(1000)
        .all(&state.db)
        .await?;
    for row in &old {
        state.storage.remove_parts(&row.storage_id).await?;
        export::Entity::delete_by_id(row.id).exec(&state.db).await?;
    }
    Ok(old.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_export_routes_are_called() {
        let uri = |path: &str, query: Value| {
            ExportReq { path: path.into(), query: query.as_object().unwrap().clone() }.uri().ok()
        };
        let found = uri("/users/export", json!({"keyword": "a&b", "page": 2, "x": null, "y": ""}));
        assert_eq!(found.as_deref(), Some("/api/users/export?keyword=a%26b&page=2"));
        for bad in ["/users", "users/export", "/../x/export", "/users?x=/export", "/users%2f/export", "//e/ /export"] {
            assert_eq!(uri(bad, json!({})), None, "{bad}");
        }
    }
}
