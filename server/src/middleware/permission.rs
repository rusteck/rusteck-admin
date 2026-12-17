use axum::{
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};

use super::CurrentUser;
use crate::{error::AppError, state::AppState};

/// Allows the request only if one of the caller's roles is granted this route
/// (matched by route template + method, e.g. `PUT /api/users/{id}`).
/// Must run inside [`super::auth::require_auth`].
pub async fn require_permission(State(state): State<AppState>, req: Request, next: Next) -> Result<Response, AppError> {
    let user = req.extensions().get::<CurrentUser>().ok_or(AppError::Unauthorized)?;
    let path = req.extensions().get::<MatchedPath>().map(|p| p.as_str()).unwrap_or(req.uri().path());
    if user.tenant_id != crate::tenant::PLATFORM && !crate::tenant::tenant_may_call(req.method().as_str(), path) {
        return Err(AppError::Forbidden(format!("{} {path} is for the platform only", req.method())));
    }
    if user.is_admin {
        return Ok(next.run(req).await);
    }
    if !state.cache.perm_index(&state.db).await?.allows(&user.role_ids, req.method().as_str(), path) {
        return Err(AppError::Forbidden(format!("no permission for {} {path}", req.method())));
    }
    Ok(next.run(req).await)
}

/// After a successful write, drops cached users and permissions: whatever it changed applies to
/// the next request.
pub async fn invalidate_on_write(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let write = !req.method().is_safe();
    let response = next.run(req).await;
    if write && response.status().is_success() {
        state.cache.invalidate();
    }
    response
}
