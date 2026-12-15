//! Row-level visibility: which users' records the caller may see, from the data scope of the
//! roles in effect.

use std::collections::BTreeSet;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect};

use crate::{
    entity::{role, role_data_role, user, user_role},
    error::AppError,
    middleware::CurrentUser,
};

pub const ALL: &str = "all";
pub const ROLES: &str = "roles";
pub const SELF: &str = "self";
pub const SCOPES: [&str; 3] = [ALL, ROLES, SELF];

/// User ids whose records `current` may see; `None` means everyone.
///
/// Scopes widen each other: holding one `all` role sees everything, otherwise the union of what
/// each role allows. One's own records are always visible.
pub async fn visible_users(db: &DatabaseConnection, current: &CurrentUser) -> Result<Option<Vec<i64>>, AppError> {
    let within = within_tenant(db, current).await?;
    let Some(mut visible) = users_by_role(db, current).await? else { return Ok(within) };
    if let Some(tenant_users) = within {
        let tenant_users: BTreeSet<i64> = tenant_users.into_iter().collect();
        visible.retain(|id| tenant_users.contains(id));
    }
    Ok(Some(visible))
}

/// A tenant user's fellow users; `None` for the platform.
async fn within_tenant(db: &DatabaseConnection, current: &CurrentUser) -> Result<Option<Vec<i64>>, AppError> {
    let Some(tenant) = crate::tenant::scope(current) else { return Ok(None) };
    let ids = user::Entity::find()
        .filter(user::Column::TenantId.eq(tenant))
        .select_only()
        .column(user::Column::Id)
        .into_tuple()
        .all(db)
        .await?;
    Ok(Some(ids))
}

/// What the roles' data scopes allow, ignoring tenants.
async fn users_by_role(db: &DatabaseConnection, current: &CurrentUser) -> Result<Option<Vec<i64>>, AppError> {
    if current.is_admin {
        return Ok(None);
    }
    let roles = role::Entity::find().filter(role::Column::Id.is_in(current.role_ids.clone())).all(db).await?;
    if roles.is_empty() || roles.iter().any(|r| r.data_scope == ALL) {
        // No roles means no permissions at all, so lists are already out of reach.
        return Ok(None);
    }
    let scoped: Vec<i64> = roles.iter().filter(|r| r.data_scope == ROLES).map(|r| r.id).collect();
    let targets: Vec<i64> = role_data_role::Entity::find()
        .filter(role_data_role::Column::RoleId.is_in(scoped))
        .all(db)
        .await?
        .into_iter()
        .map(|r| r.target_role_id)
        .collect();
    let mut users: BTreeSet<i64> = user_role::Entity::find()
        .filter(user_role::Column::RoleId.is_in(targets))
        .all(db)
        .await?
        .into_iter()
        .map(|ur| ur.user_id)
        .collect();
    users.insert(current.id);
    Ok(Some(users.into_iter().collect()))
}

/// Fails with 403 unless every id in `ids` is visible to `current`.
pub async fn ensure_visible(db: &DatabaseConnection, current: &CurrentUser, ids: &[i64]) -> Result<(), AppError> {
    if let Some(visible) = visible_users(db, current).await?
        && ids.iter().any(|id| !visible.contains(id))
    {
        return Err(AppError::Forbidden("outside your data scope".into()));
    }
    Ok(())
}
