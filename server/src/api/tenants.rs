//! Tenants: organizations sharing this installation (see [`crate::tenant`]). Platform only.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::header,
    response::{IntoResponse, Response},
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
    entity::{
        api, export, file, form, form_submission, menu, notification, role, role_api, role_data_role, role_menu,
        tenant, user, user_role,
    },
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_tenants, create_tenant))
        .routes(routes!(update_tenant, delete_tenant))
        .routes(routes!(export_tenant, destroy_tenant))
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
        query = query.filter(
            Condition::any().add(tenant::Column::Name.like(k.clone())).add(tenant::Column::Code.like(k.clone())),
        );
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
    /// installation. Either way no more than the caller holds: a template beyond that is refused
    /// (403) unless the caller is a platform admin.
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

/// What a new tenant's admin role gets: a platform role's grants, or the default package; never
/// more than the caller may grant (see [`crate::tenant::grantable`]).
///
/// A template holding anything beyond the caller is refused outright (403), like assigning such a
/// role; the default package is cut down to what the caller holds. Platform admins are unlimited.
async fn package(
    state: &AppState,
    current: &CurrentUser,
    template: Option<i64>,
) -> Result<(Vec<i64>, Vec<i64>), AppError> {
    let (menus, apis) = template_or_default(state, template).await?;
    let Some((own_menus, own_apis)) = crate::tenant::grantable(&state.db, current).await? else {
        return Ok((menus, apis));
    };
    if template.is_some() {
        if menus.iter().any(|m| !own_menus.contains(m)) || apis.iter().any(|a| !own_apis.contains(a)) {
            return Err(AppError::Forbidden(
                "the template role holds permissions you don't have: pick one within your own".into(),
            ));
        }
        return Ok((menus, apis));
    }
    Ok((
        menus.into_iter().filter(|m| own_menus.contains(m)).collect(),
        apis.into_iter().filter(|a| own_apis.contains(a)).collect(),
    ))
}

async fn template_or_default(state: &AppState, template: Option<i64>) -> Result<(Vec<i64>, Vec<i64>), AppError> {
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
async fn create_tenant(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<CreateTenantReq>,
) -> ApiResult<i64> {
    check(&req.tenant)?;
    let code = req.code.trim();
    if code.is_empty() || code.len() > 32 || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(AppError::bad_request("code must be 1–32 letters, digits, - or _"));
    }
    let username = req.admin_username.trim();
    if username.is_empty() {
        return Err(AppError::bad_request("the admin needs a username"));
    }
    crate::auth::validate_password(&req.admin_password).map_err(AppError::bad_request)?;
    if tenant::Entity::find().filter(tenant::Column::Code.eq(code)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("tenant {code} exists")));
    }
    if user::Entity::find().filter(user::Column::Username.eq(username)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("username {username} already exists")));
    }
    // The tenant is new, so its role codes can't clash (they are unique per tenant).
    let role_code = format!("{code}_admin");
    let (menus, apis) = package(&state, &current, req.template_role_id).await?;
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
        password: Set(hash_password(&req.admin_password).await?),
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
    // The new admin role's grants aren't in a permission index cached before it existed.
    state.cache.invalidate_for(crate::security::Stale::Perms);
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
    state.cache.invalidate_for(crate::security::Stale::Tenant(id));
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

#[derive(Serialize, ToSchema)]
pub struct TenantExportBundle {
    pub exported_at: String,
    pub tenant: TenantExport,
    pub users: Vec<TenantUserExport>,
    pub roles: Vec<TenantRoleExport>,
    pub forms: Vec<TenantFormExport>,
    pub form_submissions: Vec<TenantFormSubmissionExport>,
    pub files: Vec<TenantFileExport>,
}

#[derive(Serialize, ToSchema)]
pub struct TenantExport {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub enabled: bool,
    pub expires_at: Option<DateTime<FixedOffset>>,
    pub max_users: Option<i32>,
    pub remark: Option<String>,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Serialize, ToSchema)]
pub struct TenantUserExport {
    pub id: i64,
    pub username: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
    pub enabled: bool,
    pub role_ids: Vec<i64>,
    pub created_at: DateTime<FixedOffset>,
    pub updated_at: DateTime<FixedOffset>,
}

#[derive(Serialize, ToSchema)]
pub struct TenantRoleExport {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    pub data_scope: String,
    pub home_path: String,
    pub menu_ids: Vec<i64>,
    pub api_ids: Vec<i64>,
    pub data_role_ids: Vec<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct TenantFormExport {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub schema: serde_json::Value,
    pub enabled: bool,
    pub created_by: i64,
    pub created_at: DateTime<FixedOffset>,
    pub updated_at: DateTime<FixedOffset>,
}

#[derive(Serialize, ToSchema)]
pub struct TenantFormSubmissionExport {
    pub id: i64,
    pub form_id: i64,
    pub data: serde_json::Value,
    pub user_id: i64,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Serialize, ToSchema)]
pub struct TenantFileExport {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub ext: String,
    pub kind: String,
    pub mime: String,
    pub size: i64,
    pub uploader_id: Option<i64>,
    pub category_id: Option<i64>,
    pub created_at: DateTime<FixedOffset>,
}

async fn load_export(state: &AppState, id: i64) -> Result<TenantExportBundle, AppError> {
    if id == crate::tenant::PLATFORM {
        return Err(AppError::bad_request("the platform tenant cannot be exported"));
    }
    let t = tenant::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("tenant"))?;
    let users = user::Entity::find().filter(user::Column::TenantId.eq(t.id)).all(&state.db).await?;
    let user_ids: Vec<i64> = users.iter().map(|u| u.id).collect();
    let roles = role::Entity::find().filter(role::Column::TenantId.eq(t.id)).all(&state.db).await?;
    let user_roles = if user_ids.is_empty() {
        vec![]
    } else {
        user_role::Entity::find().filter(user_role::Column::UserId.is_in(user_ids.clone())).all(&state.db).await?
    };
    let roles_by_user: std::collections::HashMap<i64, Vec<i64>> =
        user_roles.into_iter().fold(std::collections::HashMap::new(), |mut map, ur| {
            map.entry(ur.user_id).or_default().push(ur.role_id);
            map
        });
    let mut exported_roles = Vec::new();
    for r in roles {
        let menu_ids = role_menu::Entity::find()
            .filter(role_menu::Column::RoleId.eq(r.id))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|m| m.menu_id)
            .collect();
        let api_ids = role_api::Entity::find()
            .filter(role_api::Column::RoleId.eq(r.id))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|a| a.api_id)
            .collect();
        let data_role_ids = role_data_role::Entity::find()
            .filter(role_data_role::Column::RoleId.eq(r.id))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|d| d.target_role_id)
            .collect();
        exported_roles.push(TenantRoleExport {
            id: r.id,
            name: r.name,
            code: r.code,
            description: r.description,
            data_scope: r.data_scope,
            home_path: r.home_path,
            menu_ids,
            api_ids,
            data_role_ids,
        });
    }
    let forms = form::Entity::find().filter(form::Column::TenantId.eq(t.id)).all(&state.db).await?;
    let form_ids: Vec<i64> = forms.iter().map(|f| f.id).collect();
    let submissions = if form_ids.is_empty() {
        vec![]
    } else {
        form_submission::Entity::find().filter(form_submission::Column::FormId.is_in(form_ids)).all(&state.db).await?
    };
    let files = if user_ids.is_empty() {
        vec![]
    } else {
        file::Entity::find().filter(file::Column::UploaderId.is_in(user_ids.clone())).all(&state.db).await?
    };
    Ok(TenantExportBundle {
        exported_at: Utc::now().to_rfc3339(),
        tenant: TenantExport {
            id: t.id,
            code: t.code,
            name: t.name,
            enabled: t.enabled,
            expires_at: t.expires_at,
            max_users: t.max_users,
            remark: t.remark,
            created_at: t.created_at,
        },
        users: users
            .into_iter()
            .map(|u| TenantUserExport {
                id: u.id,
                username: u.username,
                nickname: u.nickname,
                email: u.email,
                phone: u.phone,
                avatar: u.avatar,
                enabled: u.enabled,
                role_ids: roles_by_user.get(&u.id).cloned().unwrap_or_default(),
                created_at: u.created_at,
                updated_at: u.updated_at,
            })
            .collect(),
        roles: exported_roles,
        forms: forms
            .into_iter()
            .map(|f| TenantFormExport {
                id: f.id,
                key: f.key,
                name: f.name,
                description: f.description,
                schema: serde_json::from_str(&f.schema).unwrap_or(serde_json::Value::Null),
                enabled: f.enabled,
                created_by: f.created_by,
                created_at: f.created_at,
                updated_at: f.updated_at,
            })
            .collect(),
        form_submissions: submissions
            .into_iter()
            .map(|s| TenantFormSubmissionExport {
                id: s.id,
                form_id: s.form_id,
                data: serde_json::from_str(&s.data).unwrap_or(serde_json::Value::Null),
                user_id: s.user_id,
                created_at: s.created_at,
            })
            .collect(),
        files: files
            .into_iter()
            .map(|f| TenantFileExport {
                id: f.id,
                name: f.name,
                path: f.path,
                ext: f.ext,
                kind: f.kind,
                mime: f.mime,
                size: f.size,
                uploader_id: f.uploader_id,
                category_id: f.category_id,
                created_at: f.created_at,
            })
            .collect(),
    })
}

/// Download tenant-scoped data (no password hashes or file binaries)
#[utoipa::path(get, path = "/tenants/{id}/export", tag = "tenants", security(("bearer" = [])),
    responses((status = 200, body = TenantExportBundle)))]
async fn export_tenant(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Response, AppError> {
    let bundle = load_export(&state, id).await?;
    let body = serde_json::to_vec_pretty(&bundle).map_err(AppError::internal)?;
    let name = format!("tenant-{}-{}.json", bundle.tenant.code, Utc::now().format("%Y%m%d-%H%M%S"));
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        body,
    )
        .into_response())
}

#[derive(Deserialize, ToSchema)]
pub struct DestroyTenantReq {
    /// Must equal the tenant's display name.
    pub confirm: String,
}

/// Delete a tenant and all of its data (users, roles, forms, files metadata, notifications)
#[utoipa::path(post, path = "/tenants/{id}/destroy", tag = "tenants", request_body = DestroyTenantReq,
    security(("bearer" = [])), responses((status = 200)))]
async fn destroy_tenant(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<DestroyTenantReq>,
) -> ApiResult<()> {
    if id == crate::tenant::PLATFORM {
        return Err(AppError::bad_request("the platform tenant cannot be destroyed"));
    }
    let t = tenant::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("tenant"))?;
    if req.confirm != t.name {
        return Err(AppError::bad_request("confirmation must match the tenant name exactly"));
    }
    let txn = state.db.begin().await?;
    let user_ids: Vec<i64> = user::Entity::find()
        .filter(user::Column::TenantId.eq(t.id))
        .all(&txn)
        .await?
        .into_iter()
        .map(|u| u.id)
        .collect();
    let form_ids: Vec<i64> = form::Entity::find()
        .filter(form::Column::TenantId.eq(t.id))
        .all(&txn)
        .await?
        .into_iter()
        .map(|f| f.id)
        .collect();
    if !form_ids.is_empty() {
        form_submission::Entity::delete_many()
            .filter(form_submission::Column::FormId.is_in(form_ids.clone()))
            .exec(&txn)
            .await?;
        form::Entity::delete_many().filter(form::Column::Id.is_in(form_ids)).exec(&txn).await?;
    }
    if !user_ids.is_empty() {
        notification::Entity::delete_many()
            .filter(notification::Column::UserId.is_in(user_ids.clone()))
            .exec(&txn)
            .await?;
        export::Entity::delete_many().filter(export::Column::UserId.is_in(user_ids.clone())).exec(&txn).await?;
        file::Entity::delete_many().filter(file::Column::UploaderId.is_in(user_ids.clone())).exec(&txn).await?;
        user_role::Entity::delete_many().filter(user_role::Column::UserId.is_in(user_ids.clone())).exec(&txn).await?;
        user::Entity::delete_many().filter(user::Column::Id.is_in(user_ids)).exec(&txn).await?;
    }
    let role_ids: Vec<i64> = role::Entity::find()
        .filter(role::Column::TenantId.eq(t.id))
        .all(&txn)
        .await?
        .into_iter()
        .map(|r| r.id)
        .collect();
    if !role_ids.is_empty() {
        role_menu::Entity::delete_many().filter(role_menu::Column::RoleId.is_in(role_ids.clone())).exec(&txn).await?;
        role_api::Entity::delete_many().filter(role_api::Column::RoleId.is_in(role_ids.clone())).exec(&txn).await?;
        role_data_role::Entity::delete_many()
            .filter(role_data_role::Column::RoleId.is_in(role_ids.clone()))
            .exec(&txn)
            .await?;
        role::Entity::delete_many().filter(role::Column::Id.is_in(role_ids)).exec(&txn).await?;
    }
    tenant::Entity::delete_by_id(t.id).exec(&txn).await?;
    txn.commit().await?;
    state.cache.invalidate();
    ok_empty()
}
