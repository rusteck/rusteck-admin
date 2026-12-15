use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, Set,
    TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::IdsBody;
use crate::{
    datascope,
    entity::{api, menu, role, role_api, role_data_role, role_menu, user, user_role},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::{CurrentUser, auth::ADMIN_ROLE},
    state::AppState,
    tenant,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_roles, create_role))
        .routes(routes!(update_role, delete_role))
        .routes(routes!(get_role_menus, set_role_menus))
        .routes(routes!(get_role_apis, set_role_apis))
        .routes(routes!(get_data_scope, set_data_scope))
}

#[derive(Serialize, ToSchema)]
pub struct RoleVo {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    pub data_scope: String,
    pub home_path: String,
    pub user_count: u64,
    pub tenant_id: i64,
    pub created_at: DateTime<FixedOffset>,
}

/// List roles
#[utoipa::path(get, path = "/roles", tag = "roles", security(("bearer" = [])),
    responses((status = 200, body = Vec<RoleVo>)))]
async fn list_roles(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Vec<RoleVo>> {
    let mut query = role::Entity::find().order_by_asc(role::Column::Id);
    if let Some(t) = tenant::scope(&current) {
        query = query.filter(role::Column::TenantId.eq(t));
    }
    let roles = query.all(&state.db).await?;
    let mut list = Vec::with_capacity(roles.len());
    for r in roles {
        let user_count = user_role::Entity::find().filter(user_role::Column::RoleId.eq(r.id)).count(&state.db).await?;
        list.push(RoleVo {
            id: r.id,
            name: r.name,
            code: r.code,
            description: r.description,
            data_scope: r.data_scope,
            home_path: r.home_path,
            user_count,
            tenant_id: r.tenant_id,
            created_at: r.created_at,
        });
    }
    ok(list)
}

#[derive(Deserialize, ToSchema)]
pub struct RoleReq {
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    /// Page opened after sign-in; defaults to `/dashboard`.
    pub home_path: Option<String>,
    /// For the platform: create the role in this tenant.
    #[serde(default)]
    pub tenant_id: Option<i64>,
}

fn home_path(req: &RoleReq) -> Result<String, AppError> {
    let path = req.home_path.as_deref().map(str::trim).filter(|p| !p.is_empty()).unwrap_or("/dashboard");
    if !path.starts_with('/') || path.starts_with("//") {
        return Err(AppError::bad_request("home page must be an app path such as /dashboard"));
    }
    Ok(path.to_owned())
}

impl RoleReq {
    fn validate(&self) -> Result<(String, String), AppError> {
        let (name, code) = (self.name.trim().to_string(), self.code.trim().to_string());
        if name.is_empty() || code.is_empty() {
            return Err(AppError::bad_request("name and code are required"));
        }
        Ok((name, code))
    }
}

/// Create role
#[utoipa::path(post, path = "/roles", tag = "roles", request_body = RoleReq, security(("bearer" = [])))]
async fn create_role(State(state): State<AppState>, current: CurrentUser, Json(req): Json<RoleReq>) -> ApiResult<i64> {
    let (name, code) = req.validate()?;
    let tenant_id = tenant::for_new(&current, req.tenant_id);
    if tenant_id != tenant::PLATFORM && code == ADMIN_ROLE {
        return Err(AppError::Conflict(format!("role code {code} already exists")));
    }
    if role::Entity::find().filter(role::Column::Code.eq(&code)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("role code {code} already exists")));
    }
    let now = Utc::now();
    let created = role::ActiveModel {
        tenant_id: Set(tenant_id),
        name: Set(name),
        code: Set(code),
        description: Set(super::users::non_empty(req.description.clone())),
        home_path: Set(home_path(&req)?),
        data_scope: Set(datascope::ALL.into()),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

/// A role the caller may manage: one of their tenant's (any, for the platform).
async fn find_role(state: &AppState, current: &CurrentUser, id: i64) -> Result<role::Model, AppError> {
    let r = role::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("role"))?;
    tenant::ensure_own(current, r.tenant_id, "role")?;
    Ok(r)
}

/// Update role
#[utoipa::path(put, path = "/roles/{id}", tag = "roles", request_body = RoleReq, security(("bearer" = [])))]
async fn update_role(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<RoleReq>,
) -> ApiResult<()> {
    let (name, code) = req.validate()?;
    let r = find_role(&state, &current, id).await?;
    if r.code == ADMIN_ROLE && code != ADMIN_ROLE {
        return Err(AppError::bad_request("the admin role's code cannot be changed"));
    }
    let clash = role::Entity::find()
        .filter(role::Column::Code.eq(&code))
        .filter(role::Column::Id.ne(id))
        .count(&state.db)
        .await?;
    if clash > 0 {
        return Err(AppError::Conflict(format!("role code {code} already exists")));
    }
    let mut am = r.into_active_model();
    am.name = Set(name);
    am.code = Set(code);
    am.home_path = Set(home_path(&req)?);
    am.description = Set(super::users::non_empty(req.description));
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete role
#[utoipa::path(delete, path = "/roles/{id}", tag = "roles", security(("bearer" = [])))]
async fn delete_role(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    let r = find_role(&state, &current, id).await?;
    if r.code == ADMIN_ROLE {
        return Err(AppError::bad_request("the admin role cannot be deleted"));
    }
    let txn = state.db.begin().await?;
    user_role::Entity::delete_many().filter(user_role::Column::RoleId.eq(id)).exec(&txn).await?;
    role_menu::Entity::delete_many().filter(role_menu::Column::RoleId.eq(id)).exec(&txn).await?;
    role_api::Entity::delete_many().filter(role_api::Column::RoleId.eq(id)).exec(&txn).await?;
    role_data_role::Entity::delete_many()
        .filter(
            sea_orm::Condition::any()
                .add(role_data_role::Column::RoleId.eq(id))
                .add(role_data_role::Column::TargetRoleId.eq(id)),
        )
        .exec(&txn)
        .await?;
    user::Entity::update_many()
        .col_expr(user::Column::ActiveRoleId, sea_orm::sea_query::Expr::value(Option::<i64>::None))
        .filter(user::Column::ActiveRoleId.eq(id))
        .exec(&txn)
        .await?;
    role::Entity::delete_by_id(id).exec(&txn).await?;
    txn.commit().await?;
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
    find_role(&state, &current, id).await?;
    let ids = role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.eq(id))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| r.menu_id)
        .collect();
    ok(ids)
}

/// Replace the menus granted to a role
#[utoipa::path(put, path = "/roles/{id}/menus", tag = "roles", request_body = IdsBody, security(("bearer" = [])))]
async fn set_role_menus(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<IdsBody>,
) -> ApiResult<()> {
    find_role(&state, &current, id).await?;
    let mut ids = body.ids;
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty()
        && menu::Entity::find().filter(menu::Column::Id.is_in(ids.clone())).count(&state.db).await? as usize
            != ids.len()
    {
        return Err(AppError::bad_request("unknown menu id"));
    }
    if let Some((menus, _)) = tenant::grantable(&state.db, &current).await?
        && ids.iter().any(|m| !menus.contains(m))
    {
        return Err(AppError::Forbidden("you can grant only menus you have yourself".into()));
    }
    let txn = state.db.begin().await?;
    role_menu::Entity::delete_many().filter(role_menu::Column::RoleId.eq(id)).exec(&txn).await?;
    if !ids.is_empty() {
        role_menu::Entity::insert_many(
            ids.into_iter().map(|menu_id| role_menu::ActiveModel { role_id: Set(id), menu_id: Set(menu_id) }),
        )
        .exec(&txn)
        .await?;
    }
    txn.commit().await?;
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
    find_role(&state, &current, id).await?;
    let ids = role_api::Entity::find()
        .filter(role_api::Column::RoleId.eq(id))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| r.api_id)
        .collect();
    ok(ids)
}

/// Replace the APIs granted to a role
#[utoipa::path(put, path = "/roles/{id}/apis", tag = "roles", request_body = IdsBody, security(("bearer" = [])))]
async fn set_role_apis(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<IdsBody>,
) -> ApiResult<()> {
    find_role(&state, &current, id).await?;
    let mut ids = body.ids;
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty()
        && api::Entity::find().filter(api::Column::Id.is_in(ids.clone())).count(&state.db).await? as usize != ids.len()
    {
        return Err(AppError::bad_request("unknown api id"));
    }
    if let Some((_, apis)) = tenant::grantable(&state.db, &current).await?
        && ids.iter().any(|a| !apis.contains(a))
    {
        return Err(AppError::Forbidden("you can grant only APIs you have yourself".into()));
    }
    let txn = state.db.begin().await?;
    role_api::Entity::delete_many().filter(role_api::Column::RoleId.eq(id)).exec(&txn).await?;
    if !ids.is_empty() {
        role_api::Entity::insert_many(
            ids.into_iter().map(|api_id| role_api::ActiveModel { role_id: Set(id), api_id: Set(api_id) }),
        )
        .exec(&txn)
        .await?;
    }
    txn.commit().await?;
    ok_empty()
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct DataScopeBody {
    /// `all`, `roles` or `self`.
    pub scope: String,
    /// With `roles`: users holding these roles are visible.
    #[serde(default)]
    pub role_ids: Vec<i64>,
}

/// Data scope of a role
#[utoipa::path(get, path = "/roles/{id}/data-scope", tag = "roles", security(("bearer" = [])),
    responses((status = 200, body = DataScopeBody)))]
async fn get_data_scope(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<DataScopeBody> {
    let r = find_role(&state, &current, id).await?;
    let role_ids = role_data_role::Entity::find()
        .filter(role_data_role::Column::RoleId.eq(id))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| r.target_role_id)
        .collect();
    ok(DataScopeBody { scope: r.data_scope, role_ids })
}

/// Set the data scope of a role
#[utoipa::path(put, path = "/roles/{id}/data-scope", tag = "roles", request_body = DataScopeBody, security(("bearer" = [])))]
async fn set_data_scope(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<DataScopeBody>,
) -> ApiResult<()> {
    let r = find_role(&state, &current, id).await?;
    if !datascope::SCOPES.contains(&body.scope.as_str()) {
        return Err(AppError::bad_request("scope must be all, roles or self"));
    }
    let mut ids = if body.scope == datascope::ROLES { body.role_ids } else { Vec::new() };
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty()
        && role::Entity::find()
            .filter(role::Column::Id.is_in(ids.clone()))
            .filter(role::Column::TenantId.eq(r.tenant_id))
            .count(&state.db)
            .await? as usize
            != ids.len()
    {
        return Err(AppError::bad_request("unknown role id"));
    }
    let txn = state.db.begin().await?;
    role_data_role::Entity::delete_many().filter(role_data_role::Column::RoleId.eq(id)).exec(&txn).await?;
    if !ids.is_empty() {
        role_data_role::Entity::insert_many(
            ids.into_iter().map(|t| role_data_role::ActiveModel { role_id: Set(id), target_role_id: Set(t) }),
        )
        .exec(&txn)
        .await?;
    }
    let mut am = r.into_active_model();
    am.data_scope = Set(body.scope);
    am.updated_at = Set(Utc::now().into());
    am.update(&txn).await?;
    txn.commit().await?;
    ok_empty()
}
