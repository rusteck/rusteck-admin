//! Shared query builders that always apply tenant + data-scope rules.
//!
//! New list/get paths should start here instead of calling [`super::datascope`] ad hoc.

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};

use crate::{entity::user, error::AppError, middleware::CurrentUser};

use super::datascope;

/// `sys_users` rows the caller may see, ordered by id.
pub async fn users(
    db: &DatabaseConnection,
    current: &CurrentUser,
) -> Result<sea_orm::Select<user::Entity>, AppError> {
    let mut query = user::Entity::find().order_by_asc(user::Column::Id);
    if let Some(visible) = datascope::visible_users(db, current).await? {
        query = query.filter(user::Column::Id.is_in(visible));
    }
    Ok(query)
}

/// Loads one user if it is in the caller's data scope; otherwise 403 or 404.
pub async fn ensure_user(
    db: &DatabaseConnection,
    current: &CurrentUser,
    id: i64,
) -> Result<user::Model, AppError> {
    datascope::ensure_visible(db, current, &[id]).await?;
    user::Entity::find_by_id(id).one(db).await?.ok_or_else(|| AppError::not_found("user"))
}

/// Same as [`datascope::ensure_visible`]: every id must be visible.
pub async fn ensure_users(
    db: &DatabaseConnection,
    current: &CurrentUser,
    ids: &[i64],
) -> Result<(), AppError> {
    datascope::ensure_visible(db, current, ids).await
}
