//! Row-level visibility: which users' records the caller may see, from the data scope of the
//! roles in effect.

use std::collections::BTreeSet;

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect};

use crate::{
    entity::{department, role, role_data_role, user, user_role},
    error::AppError,
    middleware::CurrentUser,
    modules::departments::subtree,
};

pub const ALL: &str = "all";
pub const ROLES: &str = "roles";
pub const SELF: &str = "self";
pub const DEPT: &str = "dept";
pub const DEPT_TREE: &str = "dept_and_below";
pub const SCOPES: [&str; 5] = [ALL, ROLES, SELF, DEPT, DEPT_TREE];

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
    let Some(tenant) = super::tenant::scope(current) else { return Ok(None) };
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
    if roles.is_empty() {
        return Ok(Some(vec![current.id]));
    }
    if roles.iter().any(|r| r.data_scope == ALL) {
        return Ok(None);
    }
    let me = user::Entity::find_by_id(current.id).one(db).await?;
    let mut users: BTreeSet<i64> = BTreeSet::new();
    for r in &roles {
        match r.data_scope.as_str() {
            ROLES => {
                let targets: Vec<i64> = role_data_role::Entity::find()
                    .filter(role_data_role::Column::RoleId.eq(r.id))
                    .all(db)
                    .await?
                    .into_iter()
                    .map(|row| row.target_role_id)
                    .collect();
                if !targets.is_empty() {
                    let ids: Vec<i64> = user_role::Entity::find()
                        .filter(user_role::Column::RoleId.is_in(targets))
                        .all(db)
                        .await?
                        .into_iter()
                        .map(|ur| ur.user_id)
                        .collect();
                    users.extend(ids);
                }
            }
            DEPT => {
                if let Some(dept_id) = me.as_ref().and_then(|u| u.dept_id) {
                    let ids: Vec<i64> = user::Entity::find()
                        .filter(user::Column::DeptId.eq(dept_id))
                        .select_only()
                        .column(user::Column::Id)
                        .into_tuple()
                        .all(db)
                        .await?;
                    users.extend(ids);
                }
            }
            DEPT_TREE => {
                if let Some(dept_id) = me.as_ref().and_then(|u| u.dept_id) {
                    let tenant = me.as_ref().map(|u| u.tenant_id).unwrap_or(0);
                    let depts =
                        department::Entity::find().filter(department::Column::TenantId.eq(tenant)).all(db).await?;
                    let dept_ids = subtree(&depts, dept_id);
                    let ids: Vec<i64> = user::Entity::find()
                        .filter(user::Column::DeptId.is_in(dept_ids))
                        .select_only()
                        .column(user::Column::Id)
                        .into_tuple()
                        .all(db)
                        .await?;
                    users.extend(ids);
                }
            }
            _ => {}
        }
    }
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
