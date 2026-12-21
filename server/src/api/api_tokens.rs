//! Long-lived API tokens for scripts and other systems.
//!
//! A token is `rtk_` and 40 random characters. It is shown once, when created; the server keeps
//! only its SHA-256. A request with `Authorization: Bearer rtk_…` acts as the token's user, with
//! that user's roles at the time, so revoking a role or disabling the user applies to the token.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Duration, FixedOffset, Utc};
use rand::{Rng, distributions::Alphanumeric};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{PageData, PageQuery};
use crate::{
    entity::{api_token, user},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    state::AppState,
};

pub const PREFIX: &str = "rtk_";
const RANDOM_LEN: usize = 40;

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_tokens, create_token)).routes(routes!(delete_token))
}

/// SHA-256 of a token, as stored.
pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

#[derive(Serialize, ToSchema)]
pub struct TokenVo {
    pub id: i64,
    pub name: String,
    pub user_id: i64,
    /// The user's login name; empty when the user was deleted.
    pub username: String,
    /// The token's first characters.
    pub prefix: String,
    pub expires_at: Option<DateTime<FixedOffset>>,
    pub last_used_at: Option<DateTime<FixedOffset>>,
    /// API ids it may call; `None` for everything its user may.
    pub scopes: Option<Vec<i64>>,
    /// Requests per minute; `None` for no limit.
    pub rate_limit: Option<i32>,
    pub created_at: DateTime<FixedOffset>,
}

/// List API tokens
#[utoipa::path(get, path = "/api-tokens", tag = "api-tokens", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<TokenVo>)))]
async fn list_tokens(State(state): State<AppState>, Query(q): Query<PageQuery>) -> ApiResult<PageData<TokenVo>> {
    let (page, page_size) = q.bounds();
    let mut query = api_token::Entity::find().order_by_desc(api_token::Column::Id);
    if let Some(k) = q.keyword() {
        query = query.filter(api_token::Column::Name.like(k));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let tokens = paginator.fetch_page(page - 1).await?;
    let users =
        user::Entity::find().filter(user::Column::Id.is_in(tokens.iter().map(|t| t.user_id))).all(&state.db).await?;
    let list = tokens
        .into_iter()
        .map(|t| TokenVo {
            username: users.iter().find(|u| u.id == t.user_id).map(|u| u.username.clone()).unwrap_or_default(),
            id: t.id,
            name: t.name,
            user_id: t.user_id,
            prefix: t.prefix,
            expires_at: t.expires_at,
            last_used_at: t.last_used_at,
            scopes: t.scopes.as_deref().map(|s| serde_json::from_str(s).unwrap_or_default()),
            rate_limit: t.rate_limit,
            created_at: t.created_at,
        })
        .collect();
    ok(PageData { list, total, page, page_size })
}

#[derive(Deserialize, ToSchema)]
pub struct CreateTokenReq {
    pub name: String,
    /// The user the token acts as.
    pub user_id: i64,
    /// Days until it expires; `0` or absent for never.
    #[serde(default)]
    pub expires_days: u32,
    /// Limit it to these APIs (`sys_apis` ids); absent for everything its user may call.
    #[serde(default)]
    pub scopes: Option<Vec<i64>>,
    /// Requests per minute, 1–100000; absent for no limit.
    #[serde(default)]
    pub rate_limit: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct CreatedToken {
    pub id: i64,
    /// The token itself. Shown this once: it can't be read again.
    pub token: String,
    pub expires_at: Option<DateTime<FixedOffset>>,
}

/// A request made with an API token can't manage API tokens: a leaked token must not mint more.
fn deny_tokens(current: &CurrentUser) -> Result<(), AppError> {
    if current.via_api_token() {
        return Err(AppError::Forbidden("API tokens cannot manage API tokens".into()));
    }
    Ok(())
}

/// Create an API token (the token is returned once)
#[utoipa::path(post, path = "/api-tokens", tag = "api-tokens", request_body = CreateTokenReq, security(("bearer" = [])),
    responses((status = 200, body = CreatedToken)))]
async fn create_token(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<CreateTokenReq>,
) -> ApiResult<CreatedToken> {
    deny_tokens(&current)?;
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(AppError::bad_request("name must be 1–64 characters"));
    }
    if req.expires_days > 3650 {
        return Err(AppError::bad_request("a token can be valid for at most 3650 days"));
    }
    let owner = user::Entity::find_by_id(req.user_id).one(&state.db).await?;
    if owner.is_none() {
        return Err(AppError::bad_request("no such user"));
    }
    if req.rate_limit.is_some_and(|r| !(1..=100_000).contains(&r)) {
        return Err(AppError::bad_request("rate limit must be 1–100000 requests a minute"));
    }
    let scopes = match req.scopes {
        Some(mut ids) => {
            ids.sort_unstable();
            ids.dedup();
            if ids.is_empty() {
                return Err(AppError::bad_request("pick at least one API, or leave the token unscoped"));
            }
            let known = crate::entity::api::Entity::find()
                .filter(crate::entity::api::Column::Id.is_in(ids.clone()))
                .count(&state.db)
                .await?;
            if known != ids.len() as u64 {
                return Err(AppError::bad_request("unknown API in scopes"));
            }
            Some(serde_json::to_string(&ids).expect("serializes"))
        }
        None => None,
    };
    let random: String = rand::thread_rng().sample_iter(&Alphanumeric).take(RANDOM_LEN).map(char::from).collect();
    let token = format!("{PREFIX}{random}");
    let now = Utc::now();
    let expires_at = (req.expires_days > 0)
        .then(|| DateTime::<FixedOffset>::from(now + Duration::days(i64::from(req.expires_days))));
    let saved = api_token::ActiveModel {
        user_id: Set(req.user_id),
        name: Set(name.to_owned()),
        token_hash: Set(hash(&token)),
        prefix: Set(token.chars().take(PREFIX.len() + 6).collect()),
        expires_at: Set(expires_at),
        scopes: Set(scopes),
        rate_limit: Set(req.rate_limit),
        created_by: Set(current.id),
        created_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(CreatedToken { id: saved.id, token, expires_at })
}

/// Revoke an API token
#[utoipa::path(delete, path = "/api-tokens/{id}", tag = "api-tokens", security(("bearer" = [])))]
async fn delete_token(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    deny_tokens(&current)?;
    let gone = api_token::Entity::delete_by_id(id).exec(&state.db).await?.rows_affected;
    if gone == 0 {
        return Err(AppError::not_found("API token"));
    }
    // Other instances stop accepting it within a request, not a minute.
    state.cache.invalidate_for(crate::security::Stale::ApiTokens);
    ok_empty()
}
