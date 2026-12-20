//! Public demo (`DEMO_MODE`): visitors share the published accounts, so the few writes that would
//! lock everyone else out, fill the disk, host files on the demo's domain, or reach outside the
//! server are refused. Everything else stays open: the database is wiped every night.

use axum::{
    body::{Body, to_bytes},
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QuerySelect};

use super::CurrentUser;
use crate::{entity::user, error::AppError, state::AppState};

/// Refused for everyone on a demo: `(method, route template)`.
const BLOCKED: &[(&str, &str)] = &[
    // Login lockout, single sign-in, upload size: one visitor could lock out the rest.
    ("PUT", "/api/system/config"),
    // Outgoing mail, AI calls: cost and abuse.
    ("POST", "/api/system/mail/test"),
    ("POST", "/api/ai/codegen"),
    ("POST", "/api/ai/forms"),
    // Stored files are served from the demo's domain.
    ("POST", "/api/files"),
    ("POST", "/api/files/chunked"),
    ("PUT", "/api/files/chunked/{id}/{index}"),
    ("POST", "/api/files/chunked/{id}/complete"),
    ("POST", "/api/auth/avatar"),
    // Long-lived credentials and bulk imports of menus (external links / embeds) and params.
    ("POST", "/api/api-tokens"),
    ("POST", "/api/system/bundle"),
    // Writes into the checkout (already off without CODEGEN_ROOT; refused here as well).
    ("POST", "/api/codegen/write"),
    ("PUT", "/api/codegen/templates/{name}"),
    ("DELETE", "/api/codegen/templates/{name}"),
    ("PUT", "/api/codegen/extra-templates/{id}"),
    ("DELETE", "/api/codegen/extra-templates/{id}"),
    ("DELETE", "/api/codegen/{name}"),
    ("POST", "/api/plugins/import"),
];

/// Writes to a published account (`DEMO_ACCOUNTS`) by its id in the path.
const ACCOUNT_BY_PATH: &[(&str, &str)] =
    &[("PUT", "/api/users/{id}"), ("PUT", "/api/users/{id}/password"), ("DELETE", "/api/users/{id}")];

/// Writes to published accounts by `ids` in the JSON body.
const ACCOUNT_BY_BODY: &[(&str, &str)] = &[("DELETE", "/api/users"), ("PUT", "/api/users/status")];

/// Own-account writes a published account may not make.
const OWN_ACCOUNT: &[(&str, &str)] = &[("PUT", "/api/auth/password"), ("PUT", "/api/auth/profile")];

/// Bodies read to find `ids`; the real handlers take far less.
const MAX_IDS_BODY: usize = 1024 * 1024;

fn refused() -> AppError {
    AppError::Forbidden("disabled on the public demo (DEMO_MODE)".into())
}

fn listed(table: &[(&str, &str)], method: &str, path: &str) -> bool {
    table.iter().any(|&(m, p)| m == method && p == path)
}

/// Ids of the published accounts.
async fn account_ids(state: &AppState) -> Result<Vec<i64>, AppError> {
    let names: Vec<&str> = state.demo_accounts.iter().map(|a| a.username.as_str()).collect();
    if names.is_empty() {
        return Ok(Vec::new());
    }
    Ok(user::Entity::find()
        .select_only()
        .column(user::Column::Id)
        .filter(user::Column::Username.is_in(names))
        .into_tuple::<i64>()
        .all(&state.db)
        .await?)
}

/// Must run inside [`super::auth::require_auth`]. A no-op unless `DEMO_MODE` is on.
pub async fn guard(State(state): State<AppState>, req: Request, next: Next) -> Result<Response, AppError> {
    if !state.demo || req.method().is_safe() {
        return Ok(next.run(req).await);
    }
    let method = req.method().as_str().to_owned();
    let path =
        req.extensions().get::<MatchedPath>().map_or_else(|| req.uri().path().to_owned(), |p| p.as_str().to_owned());
    if listed(BLOCKED, &method, &path) {
        return Err(refused());
    }
    if listed(OWN_ACCOUNT, &method, &path) {
        let user = req.extensions().get::<CurrentUser>().ok_or(AppError::Unauthorized)?;
        if state.demo_accounts.iter().any(|a| a.username == user.username) {
            return Err(refused());
        }
    }
    if listed(ACCOUNT_BY_PATH, &method, &path) {
        // `…/users/{id}[/password]` (the URI may or may not still carry `/api` here).
        let mut segments = req.uri().path().split('/');
        let id = segments.by_ref().find(|s| *s == "users").and(segments.next()).and_then(|s| s.parse::<i64>().ok());
        if let Some(id) = id
            && account_ids(&state).await?.contains(&id)
        {
            return Err(refused());
        }
    }
    if listed(ACCOUNT_BY_BODY, &method, &path) {
        let (parts, body) = req.into_parts();
        let bytes = to_bytes(body, MAX_IDS_BODY).await.map_err(|_| AppError::bad_request("request body too large"))?;
        let ids: Vec<i64> = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v.get("ids").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let accounts = account_ids(&state).await?;
        if ids.iter().any(|id| accounts.contains(id)) {
            return Err(refused());
        }
        return Ok(next.run(Request::from_parts(parts, Body::from(bytes))).await);
    }
    Ok(next.run(req).await)
}
