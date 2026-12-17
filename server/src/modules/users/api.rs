//! Thin HTTP layer for users.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{
    dto::{CreateUserReq, ImportResult, ResetPasswordReq, UpdateUserReq, UserQuery, UserVo, UsersStatusReq},
    service,
};
use crate::{
    api::{IdsBody, PageData, auth},
    error::{ApiResult, AppError, ok, ok_empty},
    excel::Xlsx,
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_users, create_user, delete_users))
        .routes(routes!(set_users_status))
        .routes(routes!(update_user, delete_user))
        .routes(routes!(reset_password))
        .routes(routes!(export_users))
        .routes(routes!(import_users))
        .routes(routes!(import_template))
}

/// List users
#[utoipa::path(get, path = "/users", tag = "users", params(UserQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<UserVo>)))]
async fn list_users(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<UserQuery>,
) -> ApiResult<PageData<UserVo>> {
    ok(service::list(&state, &current, &q).await?)
}

/// Create user
#[utoipa::path(post, path = "/users", tag = "users", request_body = CreateUserReq, security(("bearer" = [])))]
async fn create_user(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<CreateUserReq>,
) -> ApiResult<i64> {
    ok(service::create(&state, &current, req).await?)
}

/// Update user
#[utoipa::path(put, path = "/users/{id}", tag = "users", request_body = UpdateUserReq, security(("bearer" = [])))]
async fn update_user(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateUserReq>,
) -> ApiResult<()> {
    service::update(&state, &current, id, req).await?;
    ok_empty()
}

/// Delete user
#[utoipa::path(delete, path = "/users/{id}", tag = "users", security(("bearer" = [])))]
async fn delete_user(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    service::delete_one(&state, &current, id).await?;
    ok_empty()
}

/// Reset a user's password
#[utoipa::path(put, path = "/users/{id}/password", tag = "users", request_body = ResetPasswordReq,
    security(("bearer" = [])))]
async fn reset_password(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<ResetPasswordReq>,
) -> ApiResult<()> {
    let user = service::reset_password(&state, &current, id, &req.password).await?;
    auth::end_sessions(&state, user).await?;
    ok_empty()
}

/// Enable or disable users
#[utoipa::path(put, path = "/users/status", tag = "users", request_body = UsersStatusReq,
    security(("bearer" = [])), responses((status = 200, body = u64)))]
async fn set_users_status(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<UsersStatusReq>,
) -> ApiResult<u64> {
    ok(service::set_status(&state, &current, req).await?)
}

/// Delete users
#[utoipa::path(delete, path = "/users", tag = "users", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn delete_users(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(body): Json<IdsBody>,
) -> ApiResult<u64> {
    ok(service::delete_many(&state, &current, body.ids).await?)
}

/// Export users (.xlsx), with the list filters
#[utoipa::path(get, path = "/users/export", tag = "users", params(UserQuery), security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn export_users(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<UserQuery>,
) -> Result<Xlsx, AppError> {
    service::export(&state, &current, &q).await
}

/// Import template (.xlsx)
#[utoipa::path(get, path = "/users/import-template", tag = "users", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn import_template() -> Result<Xlsx, AppError> {
    service::import_template()
}

/// Import users from .xlsx (multipart, field `file`). Existing usernames are skipped.
#[utoipa::path(post, path = "/users/import", tag = "users", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", content = String),
    responses((status = 200, body = ImportResult)))]
async fn import_users(
    State(state): State<AppState>,
    current: CurrentUser,
    mut form: axum::extract::Multipart,
) -> ApiResult<ImportResult> {
    let mut bytes = None;
    while let Some(field) = form.next_field().await.map_err(|e| AppError::bad_request(e.body_text()))? {
        if field.name() == Some("file") {
            bytes = Some(field.bytes().await.map_err(|e| AppError::bad_request(e.body_text()))?);
        }
    }
    let bytes = bytes.ok_or_else(|| AppError::bad_request("no file in the request"))?;
    ok(service::import(&state, &current, &bytes).await?)
}
