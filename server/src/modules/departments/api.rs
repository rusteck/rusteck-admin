//! Thin HTTP layer for departments.

use axum::{
    Json,
    extract::{Path, State},
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{
    dto::{DepartmentList, DepartmentReq},
    service,
};
use crate::{
    error::{ApiResult, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_departments, create_department))
        .routes(routes!(update_department, delete_department))
}

/// List departments (flat list and tree)
#[utoipa::path(get, path = "/departments", tag = "departments", security(("bearer" = [])),
    responses((status = 200, body = DepartmentList)))]
async fn list_departments(State(state): State<AppState>, current: CurrentUser) -> ApiResult<DepartmentList> {
    ok(service::list(&state, &current).await?)
}

/// Create department
#[utoipa::path(post, path = "/departments", tag = "departments", request_body = DepartmentReq, security(("bearer" = [])))]
async fn create_department(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<DepartmentReq>,
) -> ApiResult<i64> {
    ok(service::create(&state, &current, req).await?)
}

/// Update department
#[utoipa::path(put, path = "/departments/{id}", tag = "departments", request_body = DepartmentReq,
    security(("bearer" = [])))]
async fn update_department(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<DepartmentReq>,
) -> ApiResult<()> {
    service::update(&state, &current, id, req).await?;
    ok_empty()
}

/// Delete department
#[utoipa::path(delete, path = "/departments/{id}", tag = "departments", security(("bearer" = [])))]
async fn delete_department(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    service::delete_one(&state, &current, id).await?;
    ok_empty()
}