use axum::{
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};

use super::CurrentUser;
use crate::{
    entity::{api, role_api},
    error::AppError,
    state::AppState,
};

/// Allows the request only if one of the caller's roles is granted this route
/// (matched by route template + method, e.g. `PUT /api/users/{id}`).
/// Must run inside [`super::auth::require_auth`].
pub async fn require_permission(State(state): State<AppState>, req: Request, next: Next) -> Result<Response, AppError> {
    let user = req.extensions().get::<CurrentUser>().ok_or(AppError::Unauthorized)?;
    if user.is_admin {
        return Ok(next.run(req).await);
    }
    let path = req.extensions().get::<MatchedPath>().map(|p| p.as_str()).unwrap_or(req.uri().path());
    let api = api::Entity::find()
        .filter(api::Column::Path.eq(path))
        .filter(api::Column::Method.eq(req.method().as_str()))
        .one(&state.db)
        .await?;
    let granted = match (api, user.role_ids.is_empty()) {
        (Some(api), false) => {
            role_api::Entity::find()
                .filter(role_api::Column::ApiId.eq(api.id))
                .filter(role_api::Column::RoleId.is_in(user.role_ids.clone()))
                .count(&state.db)
                .await?
                > 0
        }
        _ => false,
    };
    if !granted {
        return Err(AppError::Forbidden(format!("no permission for {} {path}", req.method())));
    }
    Ok(next.run(req).await)
}
