//! The server's own failures: internal errors and panics, with what was done about them.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder,
    Set,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery};
use crate::{
    entity::{error_log, user},
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_error_logs, delete_error_logs)).routes(routes!(resolve_error_log))
}

#[derive(Serialize, ToSchema)]
pub struct ErrorLogVo {
    pub id: i64,
    /// `error` or `panic`.
    pub level: String,
    pub message: String,
    pub method: String,
    pub path: String,
    pub user_id: Option<i64>,
    pub username: Option<String>,
    pub resolved: bool,
    pub note: Option<String>,
    pub resolved_at: Option<DateTime<FixedOffset>>,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ErrorLogQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches the message or path.
    pub keyword: Option<String>,
    /// `open` or `resolved`.
    pub status: Option<String>,
    /// `error` or `panic`.
    pub level: Option<String>,
}

/// List server errors
#[utoipa::path(get, path = "/error-logs", tag = "error-logs", params(ErrorLogQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<ErrorLogVo>)))]
async fn list_error_logs(
    State(state): State<AppState>,
    Query(q): Query<ErrorLogQuery>,
) -> ApiResult<PageData<ErrorLogVo>> {
    let paging = PageQuery { page: q.page, page_size: q.page_size, keyword: q.keyword };
    let (page, page_size) = paging.bounds();
    let mut query = error_log::Entity::find().order_by_desc(error_log::Column::Id);
    if let Some(k) = paging.keyword() {
        query = query.filter(
            Condition::any()
                .add(error_log::Column::Message.like(k.clone()))
                .add(error_log::Column::Path.like(k.clone())),
        );
    }
    match q.status.as_deref() {
        Some("open") => query = query.filter(error_log::Column::Resolved.eq(false)),
        Some("resolved") => query = query.filter(error_log::Column::Resolved.eq(true)),
        _ => {}
    }
    if let Some(level) = q.level.filter(|l| !l.is_empty()) {
        query = query.filter(error_log::Column::Level.eq(level));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let logs = paginator.fetch_page(page - 1).await?;
    let users = user::Entity::find()
        .filter(user::Column::Id.is_in(logs.iter().filter_map(|l| l.user_id)))
        .all(&state.db)
        .await?;
    let list = logs
        .into_iter()
        .map(|l| ErrorLogVo {
            username: l.user_id.and_then(|id| users.iter().find(|u| u.id == id)).map(|u| u.username.clone()),
            id: l.id,
            level: l.level,
            message: l.message,
            method: l.method,
            path: l.path,
            user_id: l.user_id,
            resolved: l.resolved,
            note: l.note,
            resolved_at: l.resolved_at,
            created_at: l.created_at,
        })
        .collect();
    ok(PageData { list, total, page, page_size })
}

#[derive(Deserialize, ToSchema)]
pub struct ResolveReq {
    pub resolved: bool,
    /// What was done about it.
    pub note: Option<String>,
}

/// Mark a server error resolved (or open again)
#[utoipa::path(put, path = "/error-logs/{id}", tag = "error-logs", request_body = ResolveReq, security(("bearer" = [])))]
async fn resolve_error_log(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<ResolveReq>,
) -> ApiResult<()> {
    let log =
        error_log::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("error log"))?;
    let mut log = log.into_active_model();
    log.resolved = Set(req.resolved);
    log.note = Set(req.note.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()));
    log.resolved_at = Set(req.resolved.then(|| Utc::now().into()));
    log.update(&state.db).await?;
    ok_empty()
}

/// Delete server errors
#[utoipa::path(delete, path = "/error-logs", tag = "error-logs", request_body = IdsBody, security(("bearer" = [])))]
async fn delete_error_logs(State(state): State<AppState>, Json(body): Json<IdsBody>) -> ApiResult<()> {
    error_log::Entity::delete_many().filter(error_log::Column::Id.is_in(body.ids)).exec(&state.db).await?;
    ok_empty()
}
