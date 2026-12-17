//! Thin HTTP layer for positions.

use axum::{
    Json,
    extract::{Path, State},
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{
    dto::{PositionReq, PositionVo},
    service,
};
use crate::{
    error::{ApiResult, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_positions, create_position))
        .routes(routes!(update_position, delete_position))
}

/// List positions
#[utoipa::path(get, path = "/positions", tag = "positions", security(("bearer" = [])),
    responses((status = 200, body = Vec<PositionVo>)))]
async fn list_positions(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Vec<PositionVo>> {
    ok(service::list(&state, &current).await?)
}

/// Create position
#[utoipa::path(post, path = "/positions", tag = "positions", request_body = PositionReq, security(("bearer" = [])))]
async fn create_position(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<PositionReq>,
) -> ApiResult<i64> {
    ok(service::create(&state, &current, req).await?)
}

/// Update position
#[utoipa::path(put, path = "/positions/{id}", tag = "positions", request_body = PositionReq, security(("bearer" = [])))]
async fn update_position(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<PositionReq>,
) -> ApiResult<()> {
    service::update(&state, &current, id, req).await?;
    ok_empty()
}

/// Delete position
#[utoipa::path(delete, path = "/positions/{id}", tag = "positions", security(("bearer" = [])))]
async fn delete_position(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    service::delete_one(&state, &current, id).await?;
    ok_empty()
}