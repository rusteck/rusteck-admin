use axum::{
    extract::{FromRequestParts, Request, State},
    http::{header::AUTHORIZATION, request::Parts},
    middleware::Next,
    response::Response,
};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};

use crate::{
    entity::{role, user, user_role},
    error::AppError,
    state::AppState,
};

/// Role code that bypasses every API-permission check.
pub const ADMIN_ROLE: &str = "admin";

/// The authenticated caller, put into request extensions by [`require_auth`].
#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub id: i64,
    pub username: String,
    pub role_ids: Vec<i64>,
    pub is_admin: bool,
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<CurrentUser>().cloned().ok_or(AppError::Unauthorized)
    }
}

/// Rejects requests without a valid bearer token for an enabled user.
pub async fn require_auth(State(state): State<AppState>, mut req: Request, next: Next) -> Result<Response, AppError> {
    let token = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthorized)?;
    let claims = state.jwt.verify(token).ok_or(AppError::Unauthorized)?;
    let user = user::Entity::find_by_id(claims.sub).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    if !user.enabled {
        return Err(AppError::Forbidden("account is disabled".into()));
    }
    let role_ids: Vec<i64> = user_role::Entity::find()
        .filter(user_role::Column::UserId.eq(user.id))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| r.role_id)
        .collect();
    let is_admin = !role_ids.is_empty()
        && role::Entity::find()
            .filter(role::Column::Id.is_in(role_ids.clone()))
            .filter(role::Column::Code.eq(ADMIN_ROLE))
            .count(&state.db)
            .await?
            > 0;
    req.extensions_mut().insert(CurrentUser { id: user.id, username: user.username, role_ids, is_admin });
    Ok(next.run(req).await)
}
