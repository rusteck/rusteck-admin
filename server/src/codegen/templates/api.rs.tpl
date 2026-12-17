//! Thin HTTP layer for __TITLE_DOC__.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{
    dto::{Filters, OptionItem, Req},
    entity::Model,
    service,
};
use crate::{
    api::{IdsBody, PageData, PageQuery},
    error::{ApiResult, AppError, ok, ok_empty},
    excel::Xlsx,
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list, create, delete))
        .routes(routes!(update))
        .routes(routes!(export))
        .routes(routes!(options))
}

/// List __TITLE_DOC__
#[utoipa::path(get, path = "/plugins/__NAME__/items", tag = "plugin: __NAME__", params(PageQuery, Filters),
    security(("bearer" = [])), responses((status = 200, body = PageData<Model>)))]
async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<PageQuery>,
    Query(f): Query<Filters>,
) -> ApiResult<PageData<Model>> {
    ok(service::list(&state, &current, &q, &f).await?)
}

/// Create __TITLE_DOC__
#[utoipa::path(post, path = "/plugins/__NAME__/items", tag = "plugin: __NAME__", request_body = Req,
    security(("bearer" = [])))]
async fn create(State(state): State<AppState>, current: CurrentUser, Json(req): Json<Req>) -> ApiResult<__ID__> {
    ok(service::create(&state, &current, req).await?)
}

/// Update __TITLE_DOC__
#[utoipa::path(put, path = "/plugins/__NAME__/items/{id}", tag = "plugin: __NAME__", request_body = Req,
    security(("bearer" = [])))]
async fn update(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<__ID__>,
    Json(req): Json<Req>,
) -> ApiResult<()> {
    service::update(&state, &current, id, req).await?;
    ok_empty()
}

/// Delete __TITLE_DOC__
#[utoipa::path(delete, path = "/plugins/__NAME__/items", tag = "plugin: __NAME__", request_body = IdsBody,
    security(("bearer" = [])), responses((status = 200, body = u64)))]
async fn delete(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(body): Json<IdsBody>,
) -> ApiResult<u64> {
    ok(service::delete_many(&state, &current, body.ids).await?)
}

/// Export __TITLE_DOC__ (.xlsx), with the list filters
#[utoipa::path(get, path = "/plugins/__NAME__/export", tag = "plugin: __NAME__", params(PageQuery, Filters),
    security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn export(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<PageQuery>,
    Query(f): Query<Filters>,
) -> Result<Xlsx, AppError> {
    service::export(&state, &current, &q, &f).await
}

/// __TITLE_DOC__ as select options, for fields of other plugins that point here
#[utoipa::path(get, path = "/plugins/__NAME__/options", tag = "plugin: __NAME__", security(("bearer" = [])),
    responses((status = 200, body = Vec<OptionItem>)))]
async fn options(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Vec<OptionItem>> {
    ok(service::options(&state, &current).await?)
}