use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, FixedOffset};
use sea_orm::{ColumnTrait, Condition, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery};
use crate::{
    entity::operation_log,
    error::{ApiResult, AppError, ok},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_logs, delete_logs))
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
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LogQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches username or path.
    pub keyword: Option<String>,
    pub method: Option<String>,
}

/// List operation logs
#[utoipa::path(get, path = "/operation-logs", tag = "operation-logs", params(LogQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<LogVo>)))]
async fn list_logs(State(state): State<AppState>, Query(q): Query<LogQuery>) -> ApiResult<PageData<LogVo>> {
    let pq = PageQuery { page: q.page, page_size: q.page_size, keyword: q.keyword };
    let (page, page_size) = pq.bounds();
    let mut query = operation_log::Entity::find().order_by_desc(operation_log::Column::Id);
    if let Some(kw) = pq.keyword() {
        query = query.filter(
            Condition::any().add(operation_log::Column::Username.like(&kw)).add(operation_log::Column::Path.like(&kw)),
        );
    }
    if let Some(m) = q.method.filter(|m| !m.is_empty()) {
        query = query.filter(operation_log::Column::Method.eq(m.to_uppercase()));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let list = paginator
        .fetch_page(page - 1)
        .await?
        .into_iter()
        .map(|l| LogVo {
            id: l.id,
            user_id: l.user_id,
            username: l.username,
            method: l.method,
            path: l.path,
            status: l.status,
            latency_ms: l.latency_ms,
            ip: l.ip,
            user_agent: l.user_agent,
            created_at: l.created_at,
        })
        .collect();
    ok(PageData { list, total, page, page_size })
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
