//! Password reset by mail: a six-digit code, valid 15 minutes and for 5 tries, sent to the
//! account's address. A code (not a link) keeps the server from having to know its own URL.

use std::time::Duration;

use axum::{Json, extract::State};
use chrono::Utc;
use rand::Rng;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, QuerySelect, Set,
    sea_query::{Expr, ExprTrait, Func},
};
use serde::Deserialize;
use serde_json::json;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    auth::hash_password,
    client::ClientInfo,
    entity::user,
    error::{ApiResult, AppError, ok_empty},
    queue::Push,
    security::ResetCode,
    state::AppState,
};

const MAX_ATTEMPTS: u8 = 5;
/// How long a mailed code stays valid.
const CODE_TTL: Duration = Duration::from_secs(15 * 60);
/// Reset requests one client address may make per [`FORGOT_IP_WINDOW`], whatever addresses they
/// name: the per-address limit alone lets one client mail every account once a minute.
pub const FORGOTS_PER_IP: u64 = 10;
pub const FORGOT_IP_WINDOW: Duration = Duration::from_secs(15 * 60);

pub fn public_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(forgot)).routes(routes!(reset))
}

#[derive(Deserialize, ToSchema)]
pub struct ForgotReq {
    pub email: String,
}

#[derive(Deserialize, ToSchema)]
pub struct ResetReq {
    pub email: String,
    pub code: String,
    pub password: String,
}

fn mail_off() -> AppError {
    AppError::bad_request("password reset by mail is not set up on this server")
}

/// Send a reset code to an account's email address. Answers the same whether or not the address
/// belongs to an account; 429 past [`FORGOTS_PER_IP`] requests from one client address.
#[utoipa::path(post, path = "/auth/forgot", tag = "auth", request_body = ForgotReq)]
async fn forgot(State(state): State<AppState>, client: ClientInfo, Json(req): Json<ForgotReq>) -> ApiResult<()> {
    if state.setup_required().await? {
        return Err(AppError::Forbidden("finish the first-run setup before resetting passwords".into()));
    }
    if state.mailer.is_none() {
        return Err(mail_off());
    }
    // Every request counts, known address or not, so the answer still tells nothing about accounts.
    // The client address is the one `TRUSTED_PROXIES` resolves, as for login limits.
    if let Some(ip) = client.limit_key()
        && state.kv.incr(&format!("forgot-ip:{ip}"), FORGOT_IP_WINDOW).await? > FORGOTS_PER_IP
    {
        return Err(AppError::TooManyRequests("too many password reset requests; try again later".into()));
    }
    let key = req.email.trim().to_lowercase();
    // One mail a minute per address.
    if key.is_empty() || !state.kv.claim(&format!("reset-sent:{key}"), Duration::from_secs(60)).await? {
        return ok_empty();
    }
    // Exact, case-insensitive match; more than one account on an address gets no code.
    let found = user::Entity::find()
        .filter(Expr::expr(Func::lower(Expr::col(user::Column::Email))).eq(key.clone()))
        .filter(user::Column::Enabled.eq(true))
        .limit(2)
        .all(&state.db)
        .await?;
    let [account] = found.as_slice() else { return ok_empty() };
    let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000));
    let pending = ResetCode { code: code.clone(), user_id: account.id, attempts: 0 };
    state.kv.set(&format!("reset:{key}"), &pending, CODE_TTL).await?;
    let body = format!(
        "Hello {name},\n\nYour password reset code is {code}\n\nIt is valid for 15 minutes. If you did not ask for it, ignore this mail: your password stays as it is.\n\n– rusteck",
        name = account.nickname,
    );
    let to = account.email.clone().unwrap_or_default();
    // Queued in the background, so the answer takes as long whether or not the address is known.
    let mail = json!({"to": to, "subject": "Your password reset code", "body": body});
    tokio::spawn(async move {
        if let Err(e) = Push::new("send_mail", &mail).sensitive().dispatch(&state).await {
            tracing::warn!(error = %e, "could not queue the password reset mail");
        }
    });
    ok_empty()
}

/// Set a new password with a mailed code; ends every session of the account.
#[utoipa::path(post, path = "/auth/reset", tag = "auth", request_body = ResetReq)]
async fn reset(State(state): State<AppState>, Json(req): Json<ResetReq>) -> ApiResult<()> {
    if state.setup_required().await? {
        return Err(AppError::Forbidden("finish the first-run setup before resetting passwords".into()));
    }
    if state.mailer.is_none() {
        return Err(mail_off());
    }
    crate::auth::validate_password(&req.password).map_err(AppError::bad_request)?;
    let key = req.email.trim().to_lowercase();
    let wrong = || AppError::bad_request("wrong or expired code");
    let slot = format!("reset:{key}");
    // Taken out while checking, so two guesses at once can't both use the same attempt.
    let mut pending = state.kv.take::<ResetCode>(&slot).await?.ok_or_else(wrong)?;
    if pending.code != req.code.trim() {
        pending.attempts += 1;
        if pending.attempts < MAX_ATTEMPTS {
            state.kv.set(&slot, &pending, CODE_TTL).await?;
        }
        return Err(wrong());
    }
    let u = user::Entity::find_by_id(pending.user_id).one(&state.db).await?.ok_or_else(wrong)?;
    let mut am = u.into_active_model();
    am.password = Set(hash_password(&req.password).await?);
    am.updated_at = Set(Utc::now().into());
    let u = am.update(&state.db).await?;
    super::auth::end_sessions(&state, u).await?;
    ok_empty()
}
