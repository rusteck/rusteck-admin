//! Tenants: organizations sharing this installation (see [`crate::tenant`]). Platform only.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder,
    Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{PageData, PageQuery};
use crate::{
    auth::hash_password,
    datascope,
    entity::{api, menu, role, role_api, role_menu, tenant, user, user_role},
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_tenants, create_tenant)).routes(routes!(update_tenant, delete_tenant))
}

/// Pages a tenant's admin role doesn't get by default: running the installation is the platform's.
const PLATFORM_PAGES: &[&str] = &[
    "/system/menus",
    "/system/apis",
    "/system/params",
    "/system/settings",
    "/system/jobs",
    "/system/queue",
    "/system/plugins",
    "/system/codegen",
    "/system/error-logs",
    "/system/server",
    "/system/api-docs",
    "/system/export-templates",
    "/system/dicts",
    "/system/api-tokens",
    "/system/tenants",
];

#[derive(Serialize, ToSchema)]
pub struct TenantVo {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub enabled: bool,
    pub expires_at: Option<DateTime<FixedOffset>>,
    pub max_users: Option<i32>,
    pub remark: Option<String>,
    pub users: u64,
    pub created_at: DateTime<FixedOffset>,
}

/// List tenants
#[utoipa::path(get, path = "/tenants", tag = "tenants", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<TenantVo>)))]
async fn list_tenants(State(state): State<AppState>, Query(q): Query<PageQuery>) -> ApiResult<PageData<TenantVo>> {
    let (page, page_size) = q.bounds();
    let mut query = tenant::Entity::find().order_by_asc(tenant::Column::Id);
    if let Some(k) = q.keyword() {
        query = query.filter(Condition::any().add(tenant::Column::Name.like(&k)).add(tenant::Column::Code.like(&k)));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let mut list = Vec::new();
    for t in paginator.fetch_page(page - 1).await? {
        let users = user::Entity::find().filter(user::Column::TenantId.eq(t.id)).count(&state.db).await?;
        list.push(TenantVo {
            id: t.id,
            code: t.code,
            name: t.name,
            enabled: t.enabled,
            expires_at: t.expires_at,
            max_users: t.max_users,
            remark: t.remark,
            users,
            created_at: t.created_at,
        });
    }
    ok(PageData { list, total, page, page_size })
}

#[derive(Deserialize, ToSchema)]
pub struct TenantReq {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub expires_at: Option<DateTime<FixedOffset>>,
    #[serde(default)]
    pub max_users: Option<i32>,
    #[serde(default)]
    pub remark: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, ToSchema)]
pub struct CreateTenantReq {
    /// Short unique code: letters, digits, `-` and `_`.
    pub code: String,
    #[serde(flatten)]
    pub tenant: TenantReq,
    /// The tenant's first user, holding its admin role.
    pub admin_username: String,
    pub admin_password: String,
    /// Copy menus and APIs from this platform role; by default everything but running the
    /// installation.
    #[serde(default)]
    pub template_role_id: Option<i64>,
}

fn check(req: &TenantReq) -> Result<(), AppError> {
    if req.name.trim().is_empty() {
        return Err(AppError::bad_request("name is required"));
    }
    if req.max_users.is_some_and(|m| m < 1) {
        return Err(AppError::bad_request("the user limit must be at least 1"));
    }
    Ok(())
}

/// What a new tenant's admin role gets: a platform role's grants, or the default package.
async fn package(state: &AppState, template: Option<i64>) -> Result<(Vec<i64>, Vec<i64>), AppError> {
    if let Some(id) = template {
        let r = role::Entity::find_by_id(id).one(&state.db).await?;
        if !r.is_some_and(|r| r.tenant_id == crate::tenant::PLATFORM) {
            return Err(AppError::bad_request("the template must be a platform role"));
        }
        let menus = role_menu::Entity::find().filter(role_menu::Column::RoleId.eq(id)).all(&state.db).await?;
        let apis = role_api::Entity::find().filter(role_api::Column::RoleId.eq(id)).all(&state.db).await?;
        let apis_all = api::Entity::find().all(&state.db).await?;
        // Even a template can't hand a tenant the platform's own routes.
        let allowed: std::collections::HashSet<i64> =
            apis_all.iter().filter(|a| crate::tenant::tenant_may_call(&a.method, &a.path)).map(|a| a.id).collect();
        return Ok((
            menus.into_iter().map(|m| m.menu_id).collect(),
            apis.into_iter().map(|a| a.api_id).filter(|id| allowed.contains(id)).collect(),
        ));
    }
    let menus = menu::Entity::find().all(&state.db).await?;
    let blocked: std::collections::HashSet<i64> =
        menus.iter().filter(|m| PLATFORM_PAGES.contains(&m.path.as_str())).map(|m| m.id).collect();
    let menu_ids =
        menus.iter().filter(|m| !blocked.contains(&m.id) && !blocked.contains(&m.parent_id)).map(|m| m.id).collect();
    let api_ids = api::Entity::find()
        .all(&state.db)
        .await?
        .into_iter()
        .filter(|a| crate::tenant::tenant_may_call(&a.method, &a.path))
        .map(|a| a.id)
        .collect();
    Ok((menu_ids, api_ids))
}

/// Create a tenant, with its admin role and first user
#[utoipa::path(post, path = "/tenants", tag = "tenants", request_body = CreateTenantReq, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn create_tenant(State(state): State<AppState>, Json(req): Json<CreateTenantReq>) -> ApiResult<i64> {
    check(&req.tenant)?;
    let code = req.code.trim();
    if code.is_empty() || code.len() > 32 || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(AppError::bad_request("code must be 1–32 letters, digits, - or _"));
    }
    let username = req.admin_username.trim();
    if username.is_empty() || req.admin_password.len() < 6 {
        return Err(AppError::bad_request("the admin needs a username and a password of at least 6 characters"));
    }
    if tenant::Entity::find().filter(tenant::Column::Code.eq(code)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("tenant {code} exists")));
    }
    if user::Entity::find().filter(user::Column::Username.eq(username)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("username {username} already exists")));
    }
    let role_code = format!("{code}_admin");
    if role::Entity::find().filter(role::Column::Code.eq(&role_code)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("role code {role_code} already exists")));
    }
    let (menus, apis) = package(&state, req.template_role_id).await?;
    let now = Utc::now();
    let txn = state.db.begin().await?;
    let t = tenant::ActiveModel {
        code: Set(code.to_owned()),
        name: Set(req.tenant.name.trim().to_owned()),
        enabled: Set(req.tenant.enabled),
        expires_at: Set(req.tenant.expires_at),
        max_users: Set(req.tenant.max_users),
        remark: Set(super::users::non_empty(req.tenant.remark)),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    let r = role::ActiveModel {
        tenant_id: Set(t.id),
        name: Set(format!("{} admin", t.name)),
        code: Set(role_code),
        description: Set(None),
        home_path: Set("/dashboard".into()),
        data_scope: Set(datascope::ALL.into()),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    if !menus.is_empty() {
        role_menu::Entity::insert_many(
            menus.into_iter().map(|m| role_menu::ActiveModel { role_id: Set(r.id), menu_id: Set(m) }),
        )
        .exec(&txn)
        .await?;
    }
    if !apis.is_empty() {
        role_api::Entity::insert_many(
            apis.into_iter().map(|a| role_api::ActiveModel { role_id: Set(r.id), api_id: Set(a) }),
        )
        .exec(&txn)
        .await?;
    }
    let u = user::ActiveModel {
        tenant_id: Set(t.id),
        username: Set(username.to_owned()),
        password: Set(hash_password(&req.admin_password)?),
        nickname: Set(username.to_owned()),
        enabled: Set(true),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    user_role::ActiveModel { user_id: Set(u.id), role_id: Set(r.id) }.insert(&txn).await?;
    txn.commit().await?;
    ok(t.id)
}

/// Update a tenant (disabling or expiring it signs its users out)
#[utoipa::path(put, path = "/tenants/{id}", tag = "tenants", request_body = TenantReq, security(("bearer" = [])))]
async fn update_tenant(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<TenantReq>,
) -> ApiResult<()> {
    check(&req)?;
    let t = tenant::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("tenant"))?;
    let mut am = t.into_active_model();
    am.name = Set(req.name.trim().to_owned());
    am.enabled = Set(req.enabled);
    am.expires_at = Set(req.expires_at);
    am.max_users = Set(req.max_users);
    am.remark = Set(super::users::non_empty(req.remark));
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    // Cached sign-ins carry the tenant's standing.
    state.cache.invalidate();
    ok_empty()
}

/// Delete a tenant that has no users left
#[utoipa::path(delete, path = "/tenants/{id}", tag = "tenants", security(("bearer" = [])))]
async fn delete_tenant(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    let t = tenant::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("tenant"))?;
    let users = user::Entity::find().filter(user::Column::TenantId.eq(t.id)).count(&state.db).await?;
    if users > 0 {
        return Err(AppError::Conflict(format!(
            "{} still has {users} user(s): remove them or disable the tenant",
            t.name
        )));
    }
    let txn = state.db.begin().await?;
    let roles: Vec<i64> = role::Entity::find()
        .filter(role::Column::TenantId.eq(t.id))
        .all(&txn)
        .await?
        .into_iter()
        .map(|r| r.id)
        .collect();
    role_menu::Entity::delete_many().filter(role_menu::Column::RoleId.is_in(roles.clone())).exec(&txn).await?;
    role_api::Entity::delete_many().filter(role_api::Column::RoleId.is_in(roles.clone())).exec(&txn).await?;
    role::Entity::delete_many().filter(role::Column::Id.is_in(roles)).exec(&txn).await?;
    tenant::Entity::delete_by_id(t.id).exec(&txn).await?;
    txn.commit().await?;
    ok_empty()
}
