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
    entity::login_log,
    error::{ApiResult, AppError, ok},
    excel::{self, Xlsx},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_login_logs, delete_login_logs)).routes(routes!(export_login_logs))
}

#[derive(Serialize, ToSchema)]
pub struct LoginLogVo {
    pub id: i64,
    pub user_id: Option<i64>,
    pub username: String,
    pub success: bool,
    pub message: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<FixedOffset>,
}

impl From<login_log::Model> for LoginLogVo {
    fn from(l: login_log::Model) -> Self {
        Self {
            id: l.id,
            user_id: l.user_id,
            username: l.username,
            success: l.success,
            message: l.message,
            ip: l.ip,
            user_agent: l.user_agent,
            created_at: l.created_at,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LoginLogQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches username or IP.
    pub keyword: Option<String>,
    /// `success` or `error`.
    pub result: Option<String>,
    /// Inclusive lower bound, RFC 3339.
    pub start: Option<DateTime<FixedOffset>>,
    /// Exclusive upper bound, RFC 3339.
    pub end: Option<DateTime<FixedOffset>>,
}

/// List login attempts
#[utoipa::path(get, path = "/login-logs", tag = "login-logs", params(LoginLogQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<LoginLogVo>)))]
async fn list_login_logs(
    State(state): State<AppState>,
    current: crate::middleware::CurrentUser,
    Query(q): Query<LoginLogQuery>,
) -> ApiResult<PageData<LoginLogVo>> {
    let (page, page_size) = PageQuery { page: q.page, page_size: q.page_size, keyword: None }.bounds();
    let paginator = filtered(&state, &current, q).await?.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let list = paginator.fetch_page(page - 1).await?.into_iter().map(LoginLogVo::from).collect();
    ok(PageData { list, total, page, page_size })
}

async fn filtered(
    state: &AppState,
    current: &crate::middleware::CurrentUser,
    q: LoginLogQuery,
) -> Result<sea_orm::Select<login_log::Entity>, AppError> {
    let pq = PageQuery { page: None, page_size: None, keyword: q.keyword };
    let mut query = login_log::Entity::find().order_by_desc(login_log::Column::Id);
    if let Some(visible) = crate::datascope::visible_users(&state.db, current).await? {
        query = query.filter(login_log::Column::UserId.is_in(visible));
    }
    if let Some(kw) = pq.keyword() {
        query = query.filter(
            Condition::any()
                .add(login_log::Column::Username.like(kw.clone()))
                .add(login_log::Column::Ip.like(kw.clone())),
        );
    }
    match q.result.as_deref() {
        Some("success") => query = query.filter(login_log::Column::Success.eq(true)),
        Some("error") => query = query.filter(login_log::Column::Success.eq(false)),
        _ => {}
    }
    if let Some(start) = q.start {
        query = query.filter(login_log::Column::CreatedAt.gte(start));
    }
    if let Some(end) = q.end {
        query = query.filter(login_log::Column::CreatedAt.lt(end));
    }
    Ok(query)
}

/// Export login logs (.xlsx), with the list filters
#[utoipa::path(get, path = "/login-logs/export", tag = "login-logs", params(LoginLogQuery), security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn export_login_logs(
    State(state): State<AppState>,
    current: crate::middleware::CurrentUser,
    Query(q): Query<LoginLogQuery>,
) -> Result<Xlsx, AppError> {
    let logs = filtered(&state, &current, q).await?.limit(excel::MAX_EXPORT_ROWS).all(&state.db).await?;
    let rows = logs
        .into_iter()
        .map(|l| {
            vec![
                l.created_at.format("%Y-%m-%d %H:%M:%S").to_string().into(),
                l.username.into(),
                if l.success { "success" } else { "failure" }.into(),
                l.message.into(),
                l.ip.into(),
                l.user_agent.into(),
            ]
        })
        .collect();
    let headers = ["time", "username", "result", "message", "ip", "user_agent"];
    let bytes = excel::workbook("login-logs", &headers, rows)?;
    Ok(Xlsx { filename: format!("login-logs-{}.xlsx", chrono::Utc::now().format("%Y%m%d-%H%M%S")), bytes })
}

/// Delete login logs by id
#[utoipa::path(delete, path = "/login-logs", tag = "login-logs", request_body = IdsBody,
    security(("bearer" = [])), responses((status = 200, body = u64)))]
async fn delete_login_logs(State(state): State<AppState>, Json(body): Json<IdsBody>) -> ApiResult<u64> {
    if body.ids.is_empty() {
        return Err(AppError::bad_request("no ids given"));
    }
    let res = login_log::Entity::delete_many().filter(login_log::Column::Id.is_in(body.ids)).exec(&state.db).await?;
    ok(res.rows_affected)
}
