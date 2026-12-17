//! Multi-tenancy on shared tables: rows carry a `tenant_id`, 0 being the platform.
//!
//! - Platform users (tenant 0) see every tenant's data and alone run the installation: tenants,
//!   menus, APIs, settings, jobs, plugins, the code generator, logs of errors…
//! - A tenant's users see only their tenant: its users (so also what those users uploaded and
//!   logged), roles, forms, and generated records. They may grant roles only what they hold.

use std::collections::HashSet;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter};

use crate::{
    entity::{role_api, role_menu, tenant, user},
    error::AppError,
    middleware::CurrentUser,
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

/// Menus and APIs a tenant user may hand out: those their own roles hold. `None` for the platform.
pub async fn grantable(
    db: &DatabaseConnection,
    current: &CurrentUser,
) -> Result<Option<(HashSet<i64>, HashSet<i64>)>, AppError> {
    if scope(current).is_none() {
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
