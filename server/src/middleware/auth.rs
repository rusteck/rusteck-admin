use crate::{api::api_tokens, entity::api_token, error::AppError, state::AppState};
use axum::{
    extract::{FromRequestParts, MatchedPath, Request, State},
    http::{header::AUTHORIZATION, request::Parts},
    middleware::Next,
    response::Response,
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};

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
    /// 0 for the platform; see [`crate::tenant`].
    pub tenant_id: i64,
    /// The token's `jti`, for logout; `api:<id>` for an API token.
    pub token_id: String,
    pub token_expires_at: i64,
}

/// The caller's user id, on the response of an authenticated request.
#[derive(Clone, Copy, Debug)]
pub struct Caller(pub i64);

impl CurrentUser {
    /// Signed in with an API token rather than a login session.
    pub fn via_api_token(&self) -> bool {
        self.token_id.starts_with("api:")
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<CurrentUser>().cloned().ok_or(AppError::Unauthorized)
    }
}

/// Rejects requests without a valid, unrevoked bearer token for an enabled user.
pub async fn require_auth(State(state): State<AppState>, mut req: Request, next: Next) -> Result<Response, AppError> {
    // Tokens issued before setup (or forged with a weak secret) must not work while the wizard is open.
    if state.setup_required().await? {
        return Err(AppError::Forbidden(
            "finish the first-run setup before using the API (see /setup and the server log for the token)".into(),
        ));
    }
    let token = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthorized)?;
    let (user_id, token_id, expires_at) = if token.starts_with(api_tokens::PREFIX) {
        let found = state.cache.api_token(&state.db, &api_tokens::hash(token)).await?.ok_or(AppError::Unauthorized)?;
        if found.expires_at.is_some_and(|e| e <= Utc::now().timestamp()) {
            return Err(AppError::Unauthorized);
        }
        let method = req.method().as_str().to_owned();
        let path = req
            .extensions()
            .get::<MatchedPath>()
            .map_or_else(|| req.uri().path().to_owned(), |p| p.as_str().to_owned());
        check_token_limits(&state, &method, &path, &found).await?;
        note_use(&state, found.id).await;
        (found.user_id, format!("api:{}", found.id), found.expires_at.unwrap_or(i64::MAX))
    } else {
        let claims = state.jwt.verify(token).ok_or(AppError::Unauthorized)?;
        let entry = state.cache.auth_entry(&state.db, claims.sub).await?.ok_or(AppError::Unauthorized)?;
        if entry.token_version != claims.ver || state.cache.is_revoked(&state.db, &claims.jti).await? {
            return Err(AppError::Unauthorized);
        }
        (claims.sub, claims.jti, claims.exp)
    };
    let entry = state.cache.auth_entry(&state.db, user_id).await?.ok_or(AppError::Unauthorized)?;
    if !entry.enabled {
        return Err(AppError::Forbidden("account is disabled".into()));
    }
    if let Some(why) = entry.tenant_blocked {
        return Err(AppError::Forbidden(why.into()));
    }
    if entry.tenant_until.is_some_and(|t| t <= Utc::now().timestamp()) {
        return Err(AppError::Forbidden("the organization's subscription has expired".into()));
    }
    req.extensions_mut().insert(CurrentUser {
        id: user_id,
        username: entry.username,
        role_ids: entry.role_ids,
        all_role_ids: entry.all_role_ids,
        active_role_id: entry.active_role_id,
        is_admin: entry.is_admin,
        tenant_id: entry.tenant_id,
        token_id,
        token_expires_at: expires_at,
    });
    let mut res = next.run(req).await;
    // Lets outer layers (the error log) know who called.
    res.extensions_mut().insert(Caller(user_id));
    Ok(res)
}

/// A scoped token may call only its APIs (session routes included: they aren't in its list); a
/// rate-limited one at most so many requests a minute, across instances.
async fn check_token_limits(
    state: &AppState,
    method: &str,
    path: &str,
    token: &crate::security::ApiTokenEntry,
) -> Result<(), AppError> {
    if let Some(scopes) = &token.scopes {
        let id = state.cache.perm_index(&state.db).await?.api_id(method, path);
        if !id.is_some_and(|id| scopes.contains(&id)) {
            return Err(AppError::Forbidden(format!("this token may not call {method} {path}")));
        }
    }
    if let Some(limit) = token.rate_limit {
        let minute = Utc::now().timestamp() / 60;
        let used = state
            .kv
            .incr(&format!("token-rate:{}:{minute}", token.id), std::time::Duration::from_secs(61))
            .await
            .map_err(AppError::Internal)?;
        if used > u64::from(limit) {
            return Err(AppError::TooManyRequests(format!("this token allows {limit} requests a minute")));
        }
    }
    Ok(())
}

/// Records when an API token was last used, at most once a minute per token.
async fn note_use(state: &AppState, id: i64) {
    if !state.kv.claim(&format!("token-used:{id}"), std::time::Duration::from_secs(60)).await.unwrap_or(false) {
        return;
    }
    let db = state.db.clone();
    tokio::spawn(async move {
        let now: DateTime<FixedOffset> = Utc::now().into();
        let done = api_token::Entity::update_many()
            .col_expr(api_token::Column::LastUsedAt, Expr::value(now))
            .filter(api_token::Column::Id.eq(id))
            .exec(&db)
            .await;
        if let Err(e) = done {
            tracing::warn!(error = %e, "could not record API token use");
        }
    });
}
