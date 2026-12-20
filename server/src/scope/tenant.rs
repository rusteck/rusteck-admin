//! Multi-tenancy on shared tables: rows carry a `tenant_id`, 0 being the platform.
//!
//! - Platform users (tenant 0) see every tenant's data and alone run the installation: tenants,
//!   menus, APIs, settings, jobs, plugins, the code generator, logs of errors…
//! - A tenant's users see only their tenant: its users (so also what those users uploaded and
//!   logged), roles, forms, and generated records.
//! - Only the platform's admins grant freely; everyone else may grant roles, and assign users
//!   roles, only within what they hold themselves.

use std::collections::HashSet;

use sea_orm::{ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter};

use crate::{
    entity::{role, role_api, role_menu, tenant, user, user_role},
    error::AppError,
    middleware::{CurrentUser, auth::ADMIN_ROLE},
};

pub const PLATFORM: i64 = 0;

/// Route prefixes for running the installation: a tenant's users can't call them, whatever a
/// role grants. (`GET` of the listed read-only ones stays open: pickers need them.)
const PLATFORM_ONLY: &[&str] = &[
    "/api/tenants",
    "/api/menus",
    "/api/apis",
    "/api/params",
    "/api/sysconfig",
    "/api/jobs",
    "/api/queue",
    "/api/plugins",
    "/api/codegen",
    "/api/ai/codegen",
    "/api/error-logs",
    "/api/system",
    "/api/bundle",
    "/api/dicts",
    "/api/export-templates",
    "/api/file-categories",
    "/api/api-tokens",
];
/// Of those, readable by tenants.
const TENANT_READABLE: &[&str] = &["/api/dicts", "/api/file-categories", "/api/menus"];

/// Whether a tenant user may call this route at all.
pub fn tenant_may_call(method: &str, path: &str) -> bool {
    let under =
        |prefix: &&&str| path == **prefix || path.strip_prefix(**prefix).is_some_and(|rest| rest.starts_with('/'));
    match PLATFORM_ONLY.iter().find(under) {
        None => true,
        Some(prefix) => method == "GET" && TENANT_READABLE.contains(prefix),
    }
}

/// The tenant whose rows the caller is limited to; `None` for the platform (everything).
pub fn scope(current: &CurrentUser) -> Option<i64> {
    (current.tenant_id != PLATFORM).then_some(current.tenant_id)
}

/// 404 for a row of another tenant (as if it weren't there).
pub fn ensure_own(current: &CurrentUser, row_tenant: i64, what: &str) -> Result<(), AppError> {
    match scope(current) {
        Some(t) if t != row_tenant => Err(AppError::not_found(what)),
        _ => Ok(()),
    }
}

/// The tenant a new row goes to: the caller's, or for the platform the one asked for.
pub fn for_new(current: &CurrentUser, asked: Option<i64>) -> i64 {
    scope(current).unwrap_or_else(|| asked.unwrap_or(PLATFORM))
}

/// Why a tenant's users can't sign in, if they can't: `Some(message)`; also the expiry for checks
/// on every request.
pub async fn standing(
    db: &DatabaseConnection,
    tenant_id: i64,
) -> Result<(Option<&'static str>, Option<i64>), sea_orm::DbErr> {
    if tenant_id == PLATFORM {
        return Ok((None, None));
    }
    let Some(t) = tenant::Entity::find_by_id(tenant_id).one(db).await? else {
        return Ok((Some("the organization no longer exists"), None));
    };
    let until = t.expires_at.map(|e| e.timestamp());
    if !t.enabled {
        return Ok((Some("the organization is disabled"), until));
    }
    if until.is_some_and(|u| u <= chrono::Utc::now().timestamp()) {
        return Ok((Some("the organization's subscription has expired"), until));
    }
    Ok((None, until))
}

/// Fails unless the tenant exists and has room for `more` users.
pub async fn check_room(db: &DatabaseConnection, tenant_id: i64, more: u64) -> Result<(), AppError> {
    if tenant_id == PLATFORM {
        return Ok(());
    }
    let t = tenant::Entity::find_by_id(tenant_id)
        .one(db)
        .await?
        .ok_or_else(|| AppError::bad_request("unknown organization"))?;
    if let Some(max) = t.max_users {
        let now = user::Entity::find().filter(user::Column::TenantId.eq(tenant_id)).count(db).await?;
        if now + more > max.max(0) as u64 {
            return Err(AppError::bad_request(format!("{} may have at most {max} users", t.name)));
        }
    }
    Ok(())
}

/// Menus and APIs the caller may hand out: those their own roles hold. `None` (anything) only for
/// the platform's admins; every other caller, platform or tenant, grants at most what they have.
pub async fn grantable<C: ConnectionTrait>(
    db: &C,
    current: &CurrentUser,
) -> Result<Option<(HashSet<i64>, HashSet<i64>)>, AppError> {
    if current.is_admin {
        return Ok(None);
    }
    let menus = role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.is_in(current.all_role_ids.clone()))
        .all(db)
        .await?
        .into_iter()
        .map(|r| r.menu_id)
        .collect();
    let apis = role_api::Entity::find()
        .filter(role_api::Column::RoleId.is_in(current.all_role_ids.clone()))
        .all(db)
        .await?
        .into_iter()
        .map(|r| r.api_id)
        .collect();
    Ok(Some((menus, apis)))
}

/// Fails with 403 unless the caller may give (or take away) these roles: the platform's admin role
/// only by an admin, any other only if every menu and API it holds is [`grantable`] by the caller.
pub async fn ensure_may_assign<C: ConnectionTrait>(
    db: &C,
    current: &CurrentUser,
    role_ids: &[i64],
) -> Result<(), AppError> {
    if current.is_admin || role_ids.is_empty() {
        return Ok(());
    }
    let roles = role::Entity::find().filter(role::Column::Id.is_in(role_ids.to_vec())).all(db).await?;
    if roles.iter().any(is_admin_role) {
        return Err(AppError::Forbidden("only an administrator can assign the admin role".into()));
    }
    let Some((menus, apis)) = grantable(db, current).await? else { return Ok(()) };
    let beyond_menus = role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.is_in(role_ids.to_vec()))
        .all(db)
        .await?
        .iter()
        .any(|r| !menus.contains(&r.menu_id));
    let beyond_apis = role_api::Entity::find()
        .filter(role_api::Column::RoleId.is_in(role_ids.to_vec()))
        .all(db)
        .await?
        .iter()
        .any(|r| !apis.contains(&r.api_id));
    if beyond_menus || beyond_apis {
        return Err(AppError::Forbidden("you can assign only roles whose permissions you have yourself".into()));
    }
    Ok(())
}

/// Fails with 403 when a non-admin caller targets a platform admin's account: changing its
/// details, password or status would let them take it over.
pub async fn ensure_not_admin_account<C: ConnectionTrait>(
    db: &C,
    current: &CurrentUser,
    user_ids: &[i64],
) -> Result<(), AppError> {
    if current.is_admin || user_ids.is_empty() {
        return Ok(());
    }
    let admin_roles: Vec<i64> = role::Entity::find()
        .filter(role::Column::TenantId.eq(PLATFORM))
        .filter(role::Column::Code.eq(ADMIN_ROLE))
        .all(db)
        .await?
        .into_iter()
        .map(|r| r.id)
        .collect();
    if admin_roles.is_empty() {
        return Ok(());
    }
    let admins = user_role::Entity::find()
        .filter(user_role::Column::UserId.is_in(user_ids.to_vec()))
        .filter(user_role::Column::RoleId.is_in(admin_roles))
        .count(db)
        .await?;
    if admins > 0 {
        return Err(AppError::Forbidden("only an administrator can manage an administrator's account".into()));
    }
    Ok(())
}

/// The platform's admin role, the one that bypasses every permission check.
pub fn is_admin_role(r: &role::Model) -> bool {
    r.tenant_id == PLATFORM && r.code == ADMIN_ROLE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenants_stay_out_of_platform_routes() {
        assert!(tenant_may_call("GET", "/api/users"));
        assert!(tenant_may_call("POST", "/api/forms"));
        assert!(!tenant_may_call("GET", "/api/tenants"));
        assert!(!tenant_may_call("PUT", "/api/menus/{id}"));
        assert!(tenant_may_call("GET", "/api/dicts"));
        assert!(!tenant_may_call("POST", "/api/dicts"));
        assert!(!tenant_may_call("POST", "/api/codegen/write"));
        assert!(tenant_may_call("GET", "/api/apisx"));
    }
}
