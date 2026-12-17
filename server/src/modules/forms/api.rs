//! Thin HTTP layer for forms.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde_json::Map;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{
    dto::{FormReq, FormVo, OpenForm, SubmissionVo},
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
        .routes(routes!(list_forms, create_form, delete_forms))
        .routes(routes!(update_form))
        .routes(routes!(list_submissions, delete_submissions))
        .routes(routes!(export_submissions))
}

/// For any signed-in user: open a form and answer it.
pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(open_form, submit_form))
}

/// List forms
#[utoipa::path(get, path = "/forms", tag = "forms", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<FormVo>)))]
async fn list_forms(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<PageQuery>,
) -> ApiResult<PageData<FormVo>> {
    ok(service::list(&state, &current, &q).await?)
}

/// Create a form
#[utoipa::path(post, path = "/forms", tag = "forms", request_body = FormReq, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn create_form(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<FormReq>,
) -> ApiResult<i64> {
    ok(service::create(&state, &current, req).await?)
}

/// Update a form (answers already given are kept as they were)
#[utoipa::path(put, path = "/forms/{id}", tag = "forms", request_body = FormReq, security(("bearer" = [])))]
async fn update_form(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<FormReq>,
) -> ApiResult<()> {
    service::update(&state, &current, id, req).await?;
    ok_empty()
}

/// Delete forms and their answers
#[utoipa::path(delete, path = "/forms", tag = "forms", request_body = IdsBody, security(("bearer" = [])))]
async fn delete_forms(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(body): Json<IdsBody>,
) -> ApiResult<()> {
    service::delete_many(&state, &current, body).await?;
    ok_empty()
}

/// A form's answers, newest first
#[utoipa::path(get, path = "/forms/{id}/submissions", tag = "forms", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<SubmissionVo>)))]
async fn list_submissions(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Query(q): Query<PageQuery>,
) -> ApiResult<PageData<SubmissionVo>> {
    ok(service::list_submissions(&state, &current, id, &q).await?)
}

/// Delete answers
#[utoipa::path(delete, path = "/forms/{id}/submissions", tag = "forms", request_body = IdsBody, security(("bearer" = [])))]
async fn delete_submissions(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<IdsBody>,
) -> ApiResult<()> {
    service::delete_submissions(&state, &current, id, body).await?;
    ok_empty()
}

/// Export a form's answers as a spreadsheet
#[utoipa::path(get, path = "/forms/{id}/submissions/export", tag = "forms", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>)))]
async fn export_submissions(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Xlsx, AppError> {
    service::export_submissions(&state, &current, id).await
}

/// Open a form to fill in
#[utoipa::path(get, path = "/forms/fill/{key}", tag = "forms", security(("bearer" = [])),
    responses((status = 200, body = OpenForm)))]
async fn open_form(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(key): Path<String>,
) -> ApiResult<OpenForm> {
    ok(service::open_fill(&state, &current, &key).await?)
}

/// Submit an answer to a form
#[utoipa::path(post, path = "/forms/fill/{key}", tag = "forms", request_body = Object, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn submit_form(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(key): Path<String>,
    Json(body): Json<Map<String, serde_json::Value>>,
) -> ApiResult<i64> {
    ok(service::submit(&state, &current, &key, body).await?)
}