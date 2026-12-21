//! Role domain logic. HTTP stays in [`super::api`].

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder,
    Set, TransactionTrait,
};

use super::dto::{DataScopeBody, RoleReq, RoleVo};
use crate::{
    api::users::non_empty,
    entity::{api, menu, role, role_api, role_data_role, role_menu, user, user_role},
    error::AppError,
    middleware::{CurrentUser, auth::ADMIN_ROLE},
    scope::{datascope, tenant},
    state::AppState,
};

fn home_path(req: &RoleReq) -> Result<String, AppError> {
    let path = req.home_path.as_deref().map(str::trim).filter(|p| !p.is_empty()).unwrap_or("/dashboard");
    if !path.starts_with('/') || path.starts_with("//") {
        return Err(AppError::bad_request("home page must be an app path such as /dashboard"));
    }
    Ok(path.to_owned())
}

/// A role the caller may manage: one of their tenant's (any, for the platform).
pub async fn find_role(state: &AppState, current: &CurrentUser, id: i64) -> Result<role::Model, AppError> {
    let r = role::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("role"))?;
    tenant::ensure_own(current, r.tenant_id, "role")?;
    Ok(r)
}

pub async fn list(state: &AppState, current: &CurrentUser) -> Result<Vec<RoleVo>, AppError> {
    let mut query = role::Entity::find().order_by_asc(role::Column::Id);
    if let Some(t) = tenant::scope(current) {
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
    Ok(list)
}

pub async fn create(state: &AppState, current: &CurrentUser, req: RoleReq) -> Result<i64, AppError> {
    let (name, code) = req.validate()?;
    let tenant_id = tenant::for_new(current, req.tenant_id);
    if tenant_id != tenant::PLATFORM && code == ADMIN_ROLE {
        return Err(AppError::Conflict(format!("role code {code} already exists")));
    }
    // Codes are unique per tenant (the database enforces it too, for racing requests): another
    // tenant's roles are neither a clash nor something to reveal.
    let clash = role::Entity::find()
        .filter(role::Column::TenantId.eq(tenant_id))
        .filter(role::Column::Code.eq(&code))
        .count(&state.db)
        .await?;
    if clash > 0 {
        return Err(AppError::Conflict(format!("role code {code} already exists")));
    }
    let path = home_path(&req)?;
    let now = Utc::now();
    let created = role::ActiveModel {
        tenant_id: Set(tenant_id),
        name: Set(name),
        code: Set(code),
        description: Set(non_empty(req.description)),
        home_path: Set(path),
        data_scope: Set(datascope::ALL.into()),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    Ok(created.id)
}

pub async fn update(state: &AppState, current: &CurrentUser, id: i64, req: RoleReq) -> Result<(), AppError> {
    let (name, code) = req.validate()?;
    let r = find_role(state, current, id).await?;
    if r.code == ADMIN_ROLE && code != ADMIN_ROLE {
        return Err(AppError::bad_request("the admin role's code cannot be changed"));
    }
    let clash = role::Entity::find()
        .filter(role::Column::TenantId.eq(r.tenant_id))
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
    am.description = Set(non_empty(req.description));
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    Ok(())
}

pub async fn delete(state: &AppState, current: &CurrentUser, id: i64) -> Result<(), AppError> {
    let r = find_role(state, current, id).await?;
    if r.code == ADMIN_ROLE {
        return Err(AppError::bad_request("the admin role cannot be deleted"));
    }
    let txn = state.db.begin().await?;
    user_role::Entity::delete_many().filter(user_role::Column::RoleId.eq(id)).exec(&txn).await?;
    role_menu::Entity::delete_many().filter(role_menu::Column::RoleId.eq(id)).exec(&txn).await?;
    role_api::Entity::delete_many().filter(role_api::Column::RoleId.eq(id)).exec(&txn).await?;
    role_data_role::Entity::delete_many()
        .filter(
            Condition::any()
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
    Ok(())
}

pub async fn get_menus(state: &AppState, current: &CurrentUser, id: i64) -> Result<Vec<i64>, AppError> {
    find_role(state, current, id).await?;
    Ok(role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.eq(id))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| r.menu_id)
        .collect())
}

pub async fn set_menus(state: &AppState, current: &CurrentUser, id: i64, mut ids: Vec<i64>) -> Result<(), AppError> {
    find_role(state, current, id).await?;
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty()
        && menu::Entity::find().filter(menu::Column::Id.is_in(ids.clone())).count(&state.db).await? as usize
            != ids.len()
    {
        return Err(AppError::bad_request("unknown menu id"));
    }
    if let Some((menus, _)) = tenant::grantable(&state.db, current).await? {
        // Added or removed, every change must be within what the caller holds.
        let held: Vec<i64> = role_menu::Entity::find()
            .filter(role_menu::Column::RoleId.eq(id))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|r| r.menu_id)
            .collect();
        let mut changed = ids.iter().filter(|x| !held.contains(x)).chain(held.iter().filter(|x| !ids.contains(x)));
        if changed.any(|x| !menus.contains(x)) {
            return Err(AppError::Forbidden("you can grant or revoke only menus you have yourself".into()));
        }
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
    Ok(())
}

pub async fn get_apis(state: &AppState, current: &CurrentUser, id: i64) -> Result<Vec<i64>, AppError> {
    find_role(state, current, id).await?;
    Ok(role_api::Entity::find()
        .filter(role_api::Column::RoleId.eq(id))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| r.api_id)
        .collect())
}

pub async fn set_apis(state: &AppState, current: &CurrentUser, id: i64, mut ids: Vec<i64>) -> Result<(), AppError> {
    find_role(state, current, id).await?;
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty()
        && api::Entity::find().filter(api::Column::Id.is_in(ids.clone())).count(&state.db).await? as usize != ids.len()
    {
        return Err(AppError::bad_request("unknown api id"));
    }
    if let Some((_, apis)) = tenant::grantable(&state.db, current).await? {
        // Added or removed, every change must be within what the caller holds.
        let held: Vec<i64> = role_api::Entity::find()
            .filter(role_api::Column::RoleId.eq(id))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|r| r.api_id)
            .collect();
        let mut changed = ids.iter().filter(|x| !held.contains(x)).chain(held.iter().filter(|x| !ids.contains(x)));
        if changed.any(|x| !apis.contains(x)) {
            return Err(AppError::Forbidden("you can grant or revoke only APIs you have yourself".into()));
        }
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
    Ok(())
}

pub async fn get_data_scope(state: &AppState, current: &CurrentUser, id: i64) -> Result<DataScopeBody, AppError> {
    let r = find_role(state, current, id).await?;
    let role_ids = role_data_role::Entity::find()
        .filter(role_data_role::Column::RoleId.eq(id))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| r.target_role_id)
        .collect();
    Ok(DataScopeBody { scope: r.data_scope, role_ids })
}

pub async fn set_data_scope(
    state: &AppState,
    current: &CurrentUser,
    id: i64,
    body: DataScopeBody,
) -> Result<(), AppError> {
    let r = find_role(state, current, id).await?;
    if !datascope::SCOPES.contains(&body.scope.as_str()) {
        return Err(AppError::bad_request("scope must be all, roles, self, dept or dept_and_below"));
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
    Ok(())
}
