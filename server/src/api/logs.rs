use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, FixedOffset};
use sea_orm::{ColumnTrait, Condition, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery};
use crate::{
    entity::operation_log,
    error::{ApiResult, AppError, ok},
    excel::{self, Xlsx},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_logs, delete_logs)).routes(routes!(export_logs))
}

#[derive(Serialize, ToSchema)]
pub struct LogVo {
    pub id: i64,
    pub user_id: Option<i64>,
    pub username: Option<String>,
    pub method: String,
    pub path: String,
    pub status: i32,
    pub latency_ms: i64,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub request_body: Option<String>,
    pub response_body: Option<String>,
    pub created_at: DateTime<FixedOffset>,
}

impl From<operation_log::Model> for LogVo {
    fn from(l: operation_log::Model) -> Self {
        Self {
            id: l.id,
            user_id: l.user_id,
            username: l.username,
            method: l.method,
            path: l.path,
            status: l.status,
            latency_ms: l.latency_ms,
            ip: l.ip,
            user_agent: l.user_agent,
            request_body: l.request_body,
            response_body: l.response_body,
            created_at: l.created_at,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LogQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches username or path.
    pub keyword: Option<String>,
    pub method: Option<String>,
    /// `success` (status < 400) or `error`.
    pub result: Option<String>,
    /// Inclusive lower bound, RFC 3339 (e.g. `2026-01-31T00:00:00Z`).
    pub start: Option<DateTime<FixedOffset>>,
    /// Exclusive upper bound, RFC 3339.
    pub end: Option<DateTime<FixedOffset>>,
}

/// List operation logs
#[utoipa::path(get, path = "/operation-logs", tag = "operation-logs", params(LogQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<LogVo>)))]
async fn list_logs(
    State(state): State<AppState>,
    current: crate::middleware::CurrentUser,
    Query(q): Query<LogQuery>,
) -> ApiResult<PageData<LogVo>> {
    let (page, page_size) = PageQuery { page: q.page, page_size: q.page_size, keyword: None }.bounds();
    let paginator = filtered(&state, &current, q).await?.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let list = paginator.fetch_page(page - 1).await?.into_iter().map(LogVo::from).collect();
    ok(PageData { list, total, page, page_size })
}

async fn filtered(
    state: &AppState,
    current: &crate::middleware::CurrentUser,
    q: LogQuery,
) -> Result<sea_orm::Select<operation_log::Entity>, AppError> {
    let pq = PageQuery { page: None, page_size: None, keyword: q.keyword };
    let mut query = operation_log::Entity::find().order_by_desc(operation_log::Column::Id);
    if let Some(visible) = crate::datascope::visible_users(&state.db, current).await? {
        query = query.filter(operation_log::Column::UserId.is_in(visible));
    }
    if let Some(kw) = pq.keyword() {
        query = query.filter(
            Condition::any()
                .add(operation_log::Column::Username.like(kw.clone()))
                .add(operation_log::Column::Path.like(kw.clone())),
        );
    }
    if let Some(m) = q.method.filter(|m| !m.is_empty()) {
        query = query.filter(operation_log::Column::Method.eq(m.to_uppercase()));
    }
    match q.result.as_deref() {
        Some("success") => query = query.filter(operation_log::Column::Status.lt(400)),
        Some("error") => query = query.filter(operation_log::Column::Status.gte(400)),
        _ => {}
    }
    if let Some(start) = q.start {
        query = query.filter(operation_log::Column::CreatedAt.gte(start));
    }
    if let Some(end) = q.end {
        query = query.filter(operation_log::Column::CreatedAt.lt(end));
    }
    Ok(query)
}

/// Export operation logs (.xlsx), with the list filters
#[utoipa::path(get, path = "/operation-logs/export", tag = "operation-logs", params(LogQuery), security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn export_logs(
    State(state): State<AppState>,
    current: crate::middleware::CurrentUser,
    Query(q): Query<LogQuery>,
) -> Result<Xlsx, AppError> {
    let logs = filtered(&state, &current, q).await?.limit(excel::MAX_EXPORT_ROWS).all(&state.db).await?;
    let rows = logs
        .into_iter()
        .map(|l| {
            vec![
                l.created_at.format("%Y-%m-%d %H:%M:%S").to_string().into(),
                l.username.into(),
                l.method.into(),
                l.path.into(),
                l.status.into(),
                l.latency_ms.into(),
                l.ip.into(),
                l.user_agent.into(),
            ]
        })
        .collect();
    let headers = ["time", "user", "method", "path", "status", "latency_ms", "ip", "user_agent"];
    let bytes = excel::workbook("operation-logs", &headers, rows)?;
    Ok(Xlsx { filename: format!("operation-logs-{}.xlsx", chrono::Utc::now().format("%Y%m%d-%H%M%S")), bytes })
}

/// Delete operation logs by id
#[utoipa::path(delete, path = "/operation-logs", tag = "operation-logs", request_body = IdsBody,
    security(("bearer" = [])), responses((status = 200, body = u64)))]
async fn delete_logs(State(state): State<AppState>, Json(body): Json<IdsBody>) -> ApiResult<u64> {
    if body.ids.is_empty() {
        return Err(AppError::bad_request("no ids given"));
    }
    let res =
        operation_log::Entity::delete_many().filter(operation_log::Column::Id.is_in(body.ids)).exec(&state.db).await?;
    ok(res.rows_affected)
}
