use axum::{
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};

use super::CurrentUser;
use crate::{error::AppError, security::Stale, state::AppState};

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

/// Which cached state a router's writes can change (see [`invalidate_on_write`]).
#[derive(Clone, Copy, Debug)]
pub enum Owns {
    /// `/users…`: one user by `{id}`, otherwise (batch, import) every cached user.
    Users,
    /// `/roles…`: grants, code and holders of the role `{id}`; a new role only the index.
    Roles,
    /// `/apis…`: the route → API index.
    Apis,
}

impl Owns {
    fn stale(self, id: Option<i64>) -> Stale {
        match (self, id) {
            (Self::Users, Some(id)) => Stale::User(id),
            (Self::Users, None) => Stale::Users,
            (Self::Roles, Some(id)) => Stale::Role(id),
            (Self::Roles, None) | (Self::Apis, _) => Stale::Perms,
        }
    }
}

/// After a successful write to users, roles or APIs, drops just the cached entries it touched, so
/// the change applies to the next request. Only routers whose writes the auth and permission
/// caches depend on carry this layer; other writes (notifications, uploads, …) leave them warm.
pub async fn invalidate_on_write(State((state, owns)): State<(AppState, Owns)>, req: Request, next: Next) -> Response {
    if req.method().is_safe() {
        return next.run(req).await;
    }
    let id = path_id(&req);
    let response = next.run(req).await;
    if response.status().is_success() {
        state.cache.invalidate_for(owns.stale(id));
    }
    response
}

/// The `{id}` segment of the matched route, e.g. 7 for `PUT /api/roles/{id}/apis` at `/api/roles/7/apis`.
/// Matched from the end: inside a nested router the URI has lost the `/api` prefix the template keeps.
fn path_id(req: &Request) -> Option<i64> {
    let template = req.extensions().get::<MatchedPath>()?.as_str();
    template.rsplit('/').zip(req.uri().path().rsplit('/')).find(|(t, _)| *t == "{id}").and_then(|(_, v)| v.parse().ok())
}
