use axum::{Json, extract::State};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, QueryOrder, Set};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::menus::{MenuNode, build_tree};
use crate::{
    auth::{hash_password, verify_password},
    entity::{menu, role, role_menu, user},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub fn public_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(login))
}

pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(me))
        .routes(routes!(my_menus))
        .routes(routes!(change_password))
        .routes(routes!(update_profile))
}

#[derive(Deserialize, ToSchema)]
pub struct LoginReq {
    pub username: String,
    pub password: String,
}

#[derive(Serialize, ToSchema)]
pub struct LoginResp {
    pub token: String,
    /// Unix timestamp (seconds).
    pub expires_at: i64,
}

/// Log in
#[utoipa::path(post, path = "/auth/login", tag = "auth", request_body = LoginReq,
    responses((status = 200, body = LoginResp)))]
async fn login(State(state): State<AppState>, Json(req): Json<LoginReq>) -> ApiResult<LoginResp> {
    let invalid = || AppError::bad_request("invalid username or password");
    let user = user::Entity::find()
        .filter(user::Column::Username.eq(req.username.trim()))
        .one(&state.db)
        .await?
        .ok_or_else(invalid)?;
    if !verify_password(&req.password, &user.password) {
        return Err(invalid());
    }
    if !user.enabled {
        return Err(AppError::Forbidden("account is disabled".into()));
    }
    let (token, expires_at) = state.jwt.issue(user.id, &user.username)?;
    ok(LoginResp { token, expires_at })
}

#[derive(Serialize, ToSchema)]
pub struct RoleBrief {
    pub id: i64,
    pub name: String,
    pub code: String,
}

#[derive(Serialize, ToSchema)]
pub struct Me {
    pub id: i64,
    pub username: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
    pub roles: Vec<RoleBrief>,
    pub is_admin: bool,
}

/// Current user
#[utoipa::path(get, path = "/auth/me", tag = "auth", security(("bearer" = [])),
    responses((status = 200, body = Me)))]
async fn me(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Me> {
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    let roles = role::Entity::find()
        .filter(role::Column::Id.is_in(current.role_ids.clone()))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| RoleBrief { id: r.id, name: r.name, code: r.code })
        .collect();
    ok(Me {
        id: u.id,
        username: u.username,
        nickname: u.nickname,
        email: u.email,
        phone: u.phone,
        avatar: u.avatar,
        roles,
        is_admin: current.is_admin,
    })
}

/// Menu tree of the current user
#[utoipa::path(get, path = "/auth/menus", tag = "auth", security(("bearer" = [])),
    responses((status = 200, body = Vec<MenuNode>)))]
async fn my_menus(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Vec<MenuNode>> {
    let all =
        menu::Entity::find().order_by_asc(menu::Column::Sort).order_by_asc(menu::Column::Id).all(&state.db).await?;
    if current.is_admin {
        return ok(build_tree(all));
    }
    let granted: std::collections::HashSet<i64> = role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.is_in(current.role_ids.clone()))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|rm| rm.menu_id)
        .collect();
    // Keep granted menus plus their ancestors, so a granted page is never orphaned.
    let parent_of: std::collections::HashMap<i64, i64> = all.iter().map(|m| (m.id, m.parent_id)).collect();
    let mut visible = std::collections::HashSet::new();
    for &id in &granted {
        let mut cur = id;
        while cur != 0 && visible.insert(cur) {
            cur = parent_of.get(&cur).copied().unwrap_or(0);
        }
    }
    ok(build_tree(all.into_iter().filter(|m| visible.contains(&m.id)).collect()))
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePasswordReq {
    pub old_password: String,
    pub new_password: String,
}

/// Change own password
#[utoipa::path(put, path = "/auth/password", tag = "auth", security(("bearer" = [])),
    request_body = ChangePasswordReq)]
async fn change_password(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<ChangePasswordReq>,
) -> ApiResult<()> {
    if req.new_password.len() < 6 {
        return Err(AppError::bad_request("password must be at least 6 characters"));
    }
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    if !verify_password(&req.old_password, &u.password) {
        return Err(AppError::bad_request("old password is incorrect"));
    }
    let mut am = u.into_active_model();
    am.password = Set(hash_password(&req.new_password)?);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateProfileReq {
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
}

/// Update own profile
#[utoipa::path(put, path = "/auth/profile", tag = "auth", security(("bearer" = [])),
    request_body = UpdateProfileReq)]
async fn update_profile(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<UpdateProfileReq>,
) -> ApiResult<()> {
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    let mut am = u.into_active_model();
    am.nickname = Set(req.nickname.trim().to_string());
    am.email = Set(super::users::non_empty(req.email));
    am.phone = Set(super::users::non_empty(req.phone));
    am.avatar = Set(super::users::non_empty(req.avatar));
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}
