use crate::{error::AppError, state::AppState};
use axum::{
    extract::{FromRequestParts, Request, State},
    http::{header::AUTHORIZATION, request::Parts},
    middleware::Next,
    response::Response,
};

/// Role code that bypasses every API-permission check.
pub const ADMIN_ROLE: &str = "admin";

/// The authenticated caller, put into request extensions by [`require_auth`].
#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub id: i64,
    pub username: String,
    /// Roles in effect (just the active role, when the user picked one).
    pub role_ids: Vec<i64>,
    pub all_role_ids: Vec<i64>,
    pub active_role_id: Option<i64>,
    pub is_admin: bool,
    /// The token's `jti`, for logout.
    pub token_id: String,
    pub token_expires_at: i64,
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<CurrentUser>().cloned().ok_or(AppError::Unauthorized)
    }
}

/// Rejects requests without a valid, unrevoked bearer token for an enabled user.
pub async fn require_auth(State(state): State<AppState>, mut req: Request, next: Next) -> Result<Response, AppError> {
    let token = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthorized)?;
    let claims = state.jwt.verify(token).ok_or(AppError::Unauthorized)?;
    let entry = state.cache.auth_entry(&state.db, claims.sub).await?.ok_or(AppError::Unauthorized)?;
    if entry.token_version != claims.ver || state.cache.is_revoked(&state.db, &claims.jti).await? {
        return Err(AppError::Unauthorized);
    }
    if !entry.enabled {
        return Err(AppError::Forbidden("account is disabled".into()));
    }
    req.extensions_mut().insert(CurrentUser {
        id: claims.sub,
        username: entry.username,
        role_ids: entry.role_ids,
        all_role_ids: entry.all_role_ids,
        active_role_id: entry.active_role_id,
        is_admin: entry.is_admin,
        token_id: claims.jti,
        token_expires_at: claims.exp,
    });
    Ok(next.run(req).await)
}
