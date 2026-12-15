use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, TransactionTrait, sea_query::Expr,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery, auth::RoleBrief};
use crate::{
    auth::hash_password,
    datascope,
    entity::{role, user, user_role},
    error::{ApiResult, AppError, ok, ok_empty},
    excel::{self, Xlsx},
    middleware::CurrentUser,
    state::AppState,
};
use utoipa::IntoParams;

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

pub(crate) fn non_empty(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[derive(Serialize, ToSchema)]
pub struct UserVo {
    pub id: i64,
    pub username: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
    pub enabled: bool,
    pub roles: Vec<RoleBrief>,
    pub tenant_id: i64,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UserQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches username, nickname, email or phone.
    pub keyword: Option<String>,
    pub enabled: Option<bool>,
    pub role_id: Option<i64>,
}

/// List users
#[utoipa::path(get, path = "/users", tag = "users", params(UserQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<UserVo>)))]
async fn list_users(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<UserQuery>,
) -> ApiResult<PageData<UserVo>> {
    let query = filtered_users(&state, &current, &q).await?;
    let (page, page_size) = PageQuery { page: q.page, page_size: q.page_size, keyword: None }.bounds();
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let users = paginator.fetch_page(page - 1).await?;
    let list = with_roles(&state, users).await?;
    ok(PageData { list, total, page, page_size })
}

/// Users matching the list filters, within the caller's data scope.
async fn filtered_users(
    state: &AppState,
    current: &CurrentUser,
    q: &UserQuery,
) -> Result<sea_orm::Select<user::Entity>, AppError> {
    let (enabled, role_id) = (q.enabled, q.role_id);
    let q = PageQuery { page: None, page_size: None, keyword: q.keyword.clone() };
    let mut query = user::Entity::find().order_by_asc(user::Column::Id);
    if let Some(visible) = datascope::visible_users(&state.db, current).await? {
        query = query.filter(user::Column::Id.is_in(visible));
    }
    if let Some(enabled) = enabled {
        query = query.filter(user::Column::Enabled.eq(enabled));
    }
    if let Some(role_id) = role_id {
        let ids: Vec<i64> = user_role::Entity::find()
            .filter(user_role::Column::RoleId.eq(role_id))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|l| l.user_id)
            .collect();
        query = query.filter(user::Column::Id.is_in(ids));
    }
    if let Some(kw) = q.keyword() {
        query = query.filter(
            Condition::any()
                .add(user::Column::Username.like(&kw))
                .add(user::Column::Nickname.like(&kw))
                .add(user::Column::Email.like(&kw))
                .add(user::Column::Phone.like(&kw)),
        );
    }
    Ok(query)
}

async fn with_roles(state: &AppState, users: Vec<user::Model>) -> Result<Vec<UserVo>, AppError> {
    let ids: Vec<i64> = users.iter().map(|u| u.id).collect();
    let links = user_role::Entity::find().filter(user_role::Column::UserId.is_in(ids)).all(&state.db).await?;
    let roles: HashMap<i64, role::Model> = role::Entity::find()
        .filter(role::Column::Id.is_in(links.iter().map(|l| l.role_id).collect::<Vec<_>>()))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| (r.id, r))
        .collect();

    let list = users
        .into_iter()
        .map(|u| UserVo {
            roles: links
                .iter()
                .filter(|l| l.user_id == u.id)
                .filter_map(|l| roles.get(&l.role_id))
                .map(|r| RoleBrief {
                    id: r.id,
                    name: r.name.clone(),
                    code: r.code.clone(),
                    home_path: r.home_path.clone(),
                })
                .collect(),
            id: u.id,
            username: u.username,
            nickname: u.nickname,
            email: u.email,
            phone: u.phone,
            avatar: u.avatar,
            enabled: u.enabled,
            tenant_id: u.tenant_id,
            created_at: u.created_at,
        })
        .collect();
    Ok(list)
}

#[derive(Deserialize, ToSchema)]
pub struct CreateUserReq {
    pub username: String,
    pub password: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub enabled: Option<bool>,
    #[serde(default)]
    pub role_ids: Vec<i64>,
    /// The platform may create a user in a tenant; a tenant's users always create in their own.
    #[serde(default)]
    pub tenant_id: Option<i64>,
}

/// Replaces a user's roles; they must belong to the user's tenant.
async fn set_roles<C: ConnectionTrait>(db: &C, user_id: i64, tenant: i64, role_ids: &[i64]) -> Result<(), AppError> {
    user_role::Entity::delete_many().filter(user_role::Column::UserId.eq(user_id)).exec(db).await?;
    if !role_ids.is_empty() {
        let existing = role::Entity::find()
            .filter(role::Column::Id.is_in(role_ids.to_vec()))
            .filter(role::Column::TenantId.eq(tenant))
            .count(db)
            .await?;
        if existing as usize != role_ids.len() {
            return Err(AppError::bad_request("unknown role id"));
        }
        user_role::Entity::insert_many(
            role_ids.iter().map(|&role_id| user_role::ActiveModel { user_id: Set(user_id), role_id: Set(role_id) }),
        )
        .exec(db)
        .await?;
    }
    Ok(())
}

/// Create user
#[utoipa::path(post, path = "/users", tag = "users", request_body = CreateUserReq, security(("bearer" = [])))]
async fn create_user(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<CreateUserReq>,
) -> ApiResult<i64> {
    let username = req.username.trim().to_string();
    if username.is_empty() {
        return Err(AppError::bad_request("username is required"));
    }
    if req.password.len() < 6 {
        return Err(AppError::bad_request("password must be at least 6 characters"));
    }
    if user::Entity::find().filter(user::Column::Username.eq(&username)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("username {username} already exists")));
    }
    let tenant = crate::tenant::for_new(&current, req.tenant_id);
    crate::tenant::check_room(&state.db, tenant, 1).await?;
    let mut role_ids = req.role_ids.clone();
    role_ids.sort_unstable();
    role_ids.dedup();
    let now = Utc::now();
    let txn = state.db.begin().await?;
    let created = user::ActiveModel {
        tenant_id: Set(tenant),
        nickname: Set(if req.nickname.trim().is_empty() { username.clone() } else { req.nickname.trim().into() }),
        username: Set(username),
        password: Set(hash_password(&req.password)?),
        email: Set(non_empty(req.email)),
        phone: Set(non_empty(req.phone)),
        avatar: Set(None),
        enabled: Set(req.enabled.unwrap_or(true)),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    set_roles(&txn, created.id, tenant, &role_ids).await?;
    txn.commit().await?;
    ok(created.id)
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateUserReq {
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub enabled: bool,
    pub role_ids: Vec<i64>,
}

/// Update user
#[utoipa::path(put, path = "/users/{id}", tag = "users", request_body = UpdateUserReq, security(("bearer" = [])))]
async fn update_user(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateUserReq>,
) -> ApiResult<()> {
    datascope::ensure_visible(&state.db, &current, &[id]).await?;
    let u = user::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("user"))?;
    if id == current.id && !req.enabled {
        return Err(AppError::bad_request("you cannot disable your own account"));
    }
    let mut role_ids = req.role_ids;
    role_ids.sort_unstable();
    role_ids.dedup();
    let tenant = u.tenant_id;
    let txn = state.db.begin().await?;
    let mut am = u.into_active_model();
    am.nickname = Set(req.nickname.trim().to_string());
    am.email = Set(non_empty(req.email));
    am.phone = Set(non_empty(req.phone));
    am.enabled = Set(req.enabled);
    am.updated_at = Set(Utc::now().into());
    am.update(&txn).await?;
    set_roles(&txn, id, tenant, &role_ids).await?;
    txn.commit().await?;
    ok_empty()
}

/// Delete user
#[utoipa::path(delete, path = "/users/{id}", tag = "users", security(("bearer" = [])))]
async fn delete_user(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    if id == current.id {
        return Err(AppError::bad_request("you cannot delete your own account"));
    }
    datascope::ensure_visible(&state.db, &current, &[id]).await?;
    let txn = state.db.begin().await?;
    user_role::Entity::delete_many().filter(user_role::Column::UserId.eq(id)).exec(&txn).await?;
    let res = user::Entity::delete_by_id(id).exec(&txn).await?;
    if res.rows_affected == 0 {
        return Err(AppError::not_found("user"));
    }
    txn.commit().await?;
    ok_empty()
}

#[derive(Deserialize, ToSchema)]
pub struct ResetPasswordReq {
    pub password: String,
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
    if req.password.len() < 6 {
        return Err(AppError::bad_request("password must be at least 6 characters"));
    }
    datascope::ensure_visible(&state.db, &current, &[id]).await?;
    let u = user::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("user"))?;
    let mut am = u.into_active_model();
    am.password = Set(hash_password(&req.password)?);
    am.updated_at = Set(Utc::now().into());
    let u = am.update(&state.db).await?;
    super::auth::end_sessions(&state, u).await?;
    ok_empty()
}

#[derive(Deserialize, ToSchema)]
pub struct UsersStatusReq {
    pub ids: Vec<i64>,
    pub enabled: bool,
}

/// Enable or disable users
#[utoipa::path(put, path = "/users/status", tag = "users", request_body = UsersStatusReq,
    security(("bearer" = [])), responses((status = 200, body = u64)))]
async fn set_users_status(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<UsersStatusReq>,
) -> ApiResult<u64> {
    if req.ids.is_empty() {
        return Err(AppError::bad_request("no ids given"));
    }
    datascope::ensure_visible(&state.db, &current, &req.ids).await?;
    if !req.enabled && req.ids.contains(&current.id) {
        return Err(AppError::bad_request("you cannot disable your own account"));
    }
    let res = user::Entity::update_many()
        .col_expr(user::Column::Enabled, Expr::value(req.enabled))
        .col_expr(user::Column::UpdatedAt, Expr::value(DateTime::<FixedOffset>::from(Utc::now())))
        .filter(user::Column::Id.is_in(req.ids))
        .exec(&state.db)
        .await?;
    ok(res.rows_affected)
}

/// Delete users
#[utoipa::path(delete, path = "/users", tag = "users", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn delete_users(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(body): Json<IdsBody>,
) -> ApiResult<u64> {
    if body.ids.is_empty() {
        return Err(AppError::bad_request("no ids given"));
    }
    datascope::ensure_visible(&state.db, &current, &body.ids).await?;
    if body.ids.contains(&current.id) {
        return Err(AppError::bad_request("you cannot delete your own account"));
    }
    let txn = state.db.begin().await?;
    user_role::Entity::delete_many().filter(user_role::Column::UserId.is_in(body.ids.clone())).exec(&txn).await?;
    let res = user::Entity::delete_many().filter(user::Column::Id.is_in(body.ids)).exec(&txn).await?;
    txn.commit().await?;
    ok(res.rows_affected)
}

/// Column names shared by export, template and import.
const COLUMNS: [&str; 7] = ["username", "nickname", "email", "phone", "roles", "enabled", "password"];

/// Export users (.xlsx), with the list filters
#[utoipa::path(get, path = "/users/export", tag = "users", params(UserQuery), security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn export_users(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<UserQuery>,
) -> Result<Xlsx, AppError> {
    let users = filtered_users(&state, &current, &q).await?.limit(excel::MAX_EXPORT_ROWS).all(&state.db).await?;
    let rows = with_roles(&state, users)
        .await?
        .into_iter()
        .map(|u| {
            let roles = u.roles.iter().map(|r| r.code.as_str()).collect::<Vec<_>>().join(",");
            vec![
                u.username.into(),
                u.nickname.into(),
                u.email.into(),
                u.phone.into(),
                roles.into(),
                if u.enabled { "yes" } else { "no" }.into(),
                "".into(),
                u.created_at.format("%Y-%m-%d %H:%M:%S").to_string().into(),
            ]
        })
        .collect();
    let mut headers = COLUMNS.to_vec();
    headers.push("created_at");
    let bytes = excel::workbook("users", &headers, rows)?;
    Ok(Xlsx { filename: format!("users-{}.xlsx", Utc::now().format("%Y%m%d-%H%M%S")), bytes })
}

/// Import template (.xlsx)
#[utoipa::path(get, path = "/users/import-template", tag = "users", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")))]
async fn import_template() -> Result<Xlsx, AppError> {
    let example = vec![
        "zhangsan".into(),
        "张三".into(),
        "zhangsan@example.com".into(),
        "13800138000".into(),
        "user".into(),
        "yes".into(),
        "change-me-123".into(),
    ];
    let bytes = excel::workbook("users", &COLUMNS, vec![example])?;
    Ok(Xlsx { filename: "users-template.xlsx".into(), bytes })
}

#[derive(Serialize, ToSchema)]
pub struct ImportError {
    /// Spreadsheet row number.
    pub row: usize,
    pub message: String,
}

#[derive(Serialize, ToSchema)]
pub struct ImportResult {
    pub created: usize,
    /// Rows whose username already exists.
    pub skipped: usize,
    pub errors: Vec<ImportError>,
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
    let tenant = crate::tenant::for_new(&current, None);
    let mut bytes = None;
    while let Some(field) = form.next_field().await.map_err(|e| AppError::bad_request(e.body_text()))? {
        if field.name() == Some("file") {
            bytes = Some(field.bytes().await.map_err(|e| AppError::bad_request(e.body_text()))?);
        }
    }
    let bytes = bytes.ok_or_else(|| AppError::bad_request("no file in the request"))?;
    let rows = excel::read_rows(&bytes)?;
    if rows.first().is_some_and(|r| !r.contains_key("username")) {
        return Err(AppError::bad_request("the first row must hold column names; download the template"));
    }
    let roles: HashMap<String, i64> = role::Entity::find()
        .filter(role::Column::TenantId.eq(tenant))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| (r.code, r.id))
        .collect();
    let mut result = ImportResult { created: 0, skipped: 0, errors: Vec::new() };
    for row in rows {
        let line: usize = row["#"].parse().unwrap_or(0);
        let get = |k: &str| row.get(k).cloned().unwrap_or_default();
        let username = get("username");
        let fail = |message: String| ImportError { row: line, message };
        if username.is_empty() {
            result.errors.push(fail("username is empty".into()));
            continue;
        }
        if user::Entity::find().filter(user::Column::Username.eq(&username)).count(&state.db).await? > 0 {
            result.skipped += 1;
            continue;
        }
        let password = get("password");
        if password.chars().count() < 6 {
            result.errors.push(fail(format!("{username}: password must be at least 6 characters")));
            continue;
        }
        let mut role_ids = Vec::new();
        let mut unknown = Vec::new();
        for code in get("roles").split([',', '，', ';']).map(str::trim).filter(|c| !c.is_empty()) {
            match roles.get(code) {
                Some(id) => role_ids.push(*id),
                None => unknown.push(code.to_owned()),
            }
        }
        if !unknown.is_empty() {
            result.errors.push(fail(format!("{username}: unknown role {}", unknown.join(", "))));
            continue;
        }
        role_ids.sort_unstable();
        role_ids.dedup();
        let enabled = !matches!(get("enabled").to_lowercase().as_str(), "no" | "false" | "0" | "否" | "禁用");
        let nickname = Some(get("nickname")).filter(|n| !n.is_empty()).unwrap_or_else(|| username.clone());
        let now = Utc::now();
        if crate::tenant::check_room(&state.db, tenant, 1).await.is_err() {
            result.errors.push(fail(format!("{username}: the organization has reached its user limit")));
            continue;
        }
        let txn = state.db.begin().await?;
        let created = user::ActiveModel {
            tenant_id: Set(tenant),
            username: Set(username),
            password: Set(hash_password(&password)?),
            nickname: Set(nickname),
            email: Set(non_empty(Some(get("email")))),
            phone: Set(non_empty(Some(get("phone")))),
            enabled: Set(enabled),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        set_roles(&txn, created.id, tenant, &role_ids).await?;
        txn.commit().await?;
        result.created += 1;
    }
    ok(result)
}
