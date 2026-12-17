//! Thin HTTP layer for roles.

use axum::{
    Json,
    extract::{Path, State},
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{
    dto::{DataScopeBody, RoleReq, RoleVo},
    service,
};
use crate::{
    api::IdsBody,
    error::{ApiResult, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_roles, create_role))
        .routes(routes!(update_role, delete_role))
        .routes(routes!(get_role_menus, set_role_menus))
        .routes(routes!(get_role_apis, set_role_apis))
        .routes(routes!(get_data_scope, set_data_scope))
}

/// List roles
#[utoipa::path(get, path = "/roles", tag = "roles", security(("bearer" = [])),
    responses((status = 200, body = Vec<RoleVo>)))]
async fn list_roles(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Vec<RoleVo>> {
    ok(service::list(&state, &current).await?)
}

/// Create role
#[utoipa::path(post, path = "/roles", tag = "roles", request_body = RoleReq, security(("bearer" = [])))]
async fn create_role(State(state): State<AppState>, current: CurrentUser, Json(req): Json<RoleReq>) -> ApiResult<i64> {
    ok(service::create(&state, &current, req).await?)
}

/// Update role
#[utoipa::path(put, path = "/roles/{id}", tag = "roles", request_body = RoleReq, security(("bearer" = [])))]
async fn update_role(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<RoleReq>,
) -> ApiResult<()> {
    service::update(&state, &current, id, req).await?;
    ok_empty()
}

/// Delete role
#[utoipa::path(delete, path = "/roles/{id}", tag = "roles", security(("bearer" = [])))]
async fn delete_role(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    service::delete(&state, &current, id).await?;
    ok_empty()
}

/// Menu ids granted to a role
#[utoipa::path(get, path = "/roles/{id}/menus", tag = "roles", security(("bearer" = [])),
    responses((status = 200, body = Vec<i64>)))]
async fn get_role_menus(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<Vec<i64>> {
    ok(service::get_menus(&state, &current, id).await?)
}

/// Replace the menus granted to a role
#[utoipa::path(put, path = "/roles/{id}/menus", tag = "roles", request_body = IdsBody, security(("bearer" = [])))]
async fn set_role_menus(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<IdsBody>,
) -> ApiResult<()> {
    service::set_menus(&state, &current, id, body.ids).await?;
    ok_empty()
}

/// API ids granted to a role
#[utoipa::path(get, path = "/roles/{id}/apis", tag = "roles", security(("bearer" = [])),
    responses((status = 200, body = Vec<i64>)))]
async fn get_role_apis(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<Vec<i64>> {
    ok(service::get_apis(&state, &current, id).await?)
}

/// Replace the APIs granted to a role
#[utoipa::path(put, path = "/roles/{id}/apis", tag = "roles", request_body = IdsBody, security(("bearer" = [])))]
async fn set_role_apis(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<IdsBody>,
) -> ApiResult<()> {
    service::set_apis(&state, &current, id, body.ids).await?;
    ok_empty()
}

/// Data scope of a role
#[utoipa::path(get, path = "/roles/{id}/data-scope", tag = "roles", security(("bearer" = [])),
    responses((status = 200, body = DataScopeBody)))]
async fn get_data_scope(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<DataScopeBody> {
    ok(service::get_data_scope(&state, &current, id).await?)
}

/// Set the data scope of a role
#[utoipa::path(put, path = "/roles/{id}/data-scope", tag = "roles", request_body = DataScopeBody, security(("bearer" = [])))]
async fn set_data_scope(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<DataScopeBody>,
) -> ApiResult<()> {
    service::set_data_scope(&state, &current, id, body).await?;
    ok_empty()
}
