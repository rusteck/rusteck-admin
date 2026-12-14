use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{PageData, PageQuery, auth::RoleBrief};
use crate::{
    auth::hash_password,
    entity::{role, user, user_role},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_users, create_user))
        .routes(routes!(update_user, delete_user))
        .routes(routes!(reset_password))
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
    pub created_at: DateTime<FixedOffset>,
}

/// List users
#[utoipa::path(get, path = "/users", tag = "users", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<UserVo>)))]
async fn list_users(State(state): State<AppState>, Query(q): Query<PageQuery>) -> ApiResult<PageData<UserVo>> {
    let (page, page_size) = q.bounds();
    let mut query = user::Entity::find().order_by_asc(user::Column::Id);
    if let Some(kw) = q.keyword() {
        query = query.filter(
            Condition::any()
                .add(user::Column::Username.like(&kw))
                .add(user::Column::Nickname.like(&kw))
                .add(user::Column::Email.like(&kw))
                .add(user::Column::Phone.like(&kw)),
        );
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let users = paginator.fetch_page(page - 1).await?;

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
                .map(|r| RoleBrief { id: r.id, name: r.name.clone(), code: r.code.clone() })
                .collect(),
            id: u.id,
            username: u.username,
            nickname: u.nickname,
            email: u.email,
            phone: u.phone,
            avatar: u.avatar,
            enabled: u.enabled,
            created_at: u.created_at,
        })
        .collect();
    ok(PageData { list, total, page, page_size })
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
}

async fn set_roles<C: ConnectionTrait>(db: &C, user_id: i64, role_ids: &[i64]) -> Result<(), AppError> {
    user_role::Entity::delete_many().filter(user_role::Column::UserId.eq(user_id)).exec(db).await?;
    if !role_ids.is_empty() {
        let existing = role::Entity::find().filter(role::Column::Id.is_in(role_ids.to_vec())).count(db).await?;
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
async fn create_user(State(state): State<AppState>, Json(req): Json<CreateUserReq>) -> ApiResult<i64> {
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
    let mut role_ids = req.role_ids.clone();
    role_ids.sort_unstable();
    role_ids.dedup();
    let now = Utc::now();
    let txn = state.db.begin().await?;
    let created = user::ActiveModel {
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
    set_roles(&txn, created.id, &role_ids).await?;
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
    let u = user::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("user"))?;
    if id == current.id && !req.enabled {
        return Err(AppError::bad_request("you cannot disable your own account"));
    }
    let mut role_ids = req.role_ids;
    role_ids.sort_unstable();
    role_ids.dedup();
    let txn = state.db.begin().await?;
    let mut am = u.into_active_model();
    am.nickname = Set(req.nickname.trim().to_string());
    am.email = Set(non_empty(req.email));
    am.phone = Set(non_empty(req.phone));
    am.enabled = Set(req.enabled);
    am.updated_at = Set(Utc::now().into());
    am.update(&txn).await?;
    set_roles(&txn, id, &role_ids).await?;
    txn.commit().await?;
    ok_empty()
}

/// Delete user
#[utoipa::path(delete, path = "/users/{id}", tag = "users", security(("bearer" = [])))]
async fn delete_user(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    if id == current.id {
        return Err(AppError::bad_request("you cannot delete your own account"));
    }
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
    Path(id): Path<i64>,
    Json(req): Json<ResetPasswordReq>,
) -> ApiResult<()> {
    if req.password.len() < 6 {
        return Err(AppError::bad_request("password must be at least 6 characters"));
    }
    let u = user::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("user"))?;
    let mut am = u.into_active_model();
    am.password = Set(hash_password(&req.password)?);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}
