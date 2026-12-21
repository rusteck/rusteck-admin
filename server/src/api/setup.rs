//! First-run wizard. A fresh database starts with `system.initialized = false` and the default
//! accounts; the wizard replaces the default admin credentials, names the site and optionally
//! drops the demo account, once.

use axum::{Json, extract::State};
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set, TransactionTrait,
    sea_query::{Expr, ExprTrait},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    auth::hash_password,
    entity::{param, user, user_role},
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

pub const INITIALIZED: &str = "system.initialized";

/// `true` while the first-run wizard still needs to run.
pub async fn pending(db: &sea_orm::DatabaseConnection) -> Result<bool, sea_orm::DbErr> {
    Ok(super::params::get(db, INITIALIZED).await?.as_deref() == Some("false"))
}

pub fn public_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(status, finish))
}

#[derive(Serialize, ToSchema)]
pub struct SetupStatus {
    /// The wizard has not run yet.
    pub required: bool,
    /// `sqlite`, `postgres` or `mysql`.
    pub database: String,
    pub version: String,
    /// `POST /setup` must carry the server's setup token.
    pub token_required: bool,
    /// No database is configured yet (always false here: see [`crate::dbsetup`]).
    pub database_required: bool,
}

/// Whether the first-run wizard is pending
#[utoipa::path(get, path = "/setup", tag = "setup", responses((status = 200, body = SetupStatus)))]
async fn status(State(state): State<AppState>) -> ApiResult<SetupStatus> {
    let database = match state.db.get_database_backend() {
        sea_orm::DatabaseBackend::Sqlite => "sqlite",
        sea_orm::DatabaseBackend::Postgres => "postgres",
        _ => "mysql",
    };
    ok(SetupStatus {
        required: pending(&state.db).await?,
        database: database.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        token_required: state.setup_token.is_some(),
        database_required: false,
    })
}

#[derive(Deserialize, ToSchema)]
pub struct SetupReq {
    pub site_name: String,
    pub username: String,
    pub nickname: String,
    pub password: String,
    pub email: Option<String>,
    /// Keep the `demo` account.
    pub keep_demo: bool,
    /// The kept `demo` account's new password (required with `keep_demo`: the seeded one is public).
    #[serde(default)]
    pub demo_password: Option<String>,
    /// The setup token from the server log or `SETUP_TOKEN`.
    #[serde(default)]
    pub token: String,
}

/// `/setup?token=…` with the token percent-encoded: Render's generated values are base64, and a
/// raw `+` in a query string arrives as a space.
pub fn setup_link(token: &str) -> String {
    format!("/setup?token={}", url::form_urlencoded::byte_serialize(token.as_bytes()).collect::<String>())
}

/// Equal-length comparison that doesn't stop at the first difference.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Finish the first-run wizard (only while it is pending)
#[utoipa::path(post, path = "/setup", tag = "setup", request_body = SetupReq)]
async fn finish(State(state): State<AppState>, Json(req): Json<SetupReq>) -> ApiResult<()> {
    if let Some(expected) = state.setup_token.as_deref()
        && !same(req.token.trim(), expected)
    {
        return Err(AppError::Forbidden("wrong setup token: see the server log or SETUP_TOKEN".into()));
    }
    let username = req.username.trim();
    if username.len() < 3 || !username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-') {
        return Err(AppError::bad_request("username: at least 3 letters, digits, _ . or -"));
    }
    crate::auth::validate_password(&req.password).map_err(AppError::bad_request)?;
    if req.password.eq_ignore_ascii_case(username) {
        return Err(AppError::bad_request("choose a less guessable password"));
    }
    // The seeded demo password is in the docs: a kept demo account gets a new one.
    let demo_password = match (req.keep_demo, req.demo_password.as_deref()) {
        (false, _) => None,
        (true, None | Some("")) => return Err(AppError::bad_request("set a new password for the kept demo account")),
        (true, Some(p)) => {
            crate::auth::validate_password(p).map_err(|e| AppError::bad_request(format!("demo {e}")))?;
            if p.eq_ignore_ascii_case("demo") || p == req.password {
                return Err(AppError::bad_request("choose a different password for the demo account"));
            }
            Some(p.to_owned())
        }
    };
    if req.site_name.trim().is_empty() {
        return Err(AppError::bad_request("site name is required"));
    }
    let hash =
        hash_password(&req.password).await.map_err(|e| AppError::internal(std::io::Error::other(e.to_string())))?;
    let demo_hash = match &demo_password {
        Some(p) => Some(hash_password(p).await.map_err(|e| AppError::internal(std::io::Error::other(e.to_string())))?),
        None => None,
    };
    let now = Utc::now();
    let txn = state.db.begin().await?;
    // Claim the wizard: only the first request flips the flag.
    let claimed = param::Entity::update_many()
        .col_expr(param::Column::Value, Expr::value("true"))
        .col_expr(
            param::Column::UpdatedAt,
            Expr::value(sea_orm::Value::from(chrono::DateTime::<chrono::FixedOffset>::from(now))),
        )
        .filter(param::Column::Key.eq(INITIALIZED))
        .filter(param::Column::Value.eq("false"))
        .exec(&txn)
        .await?;
    if claimed.rows_affected == 0 {
        return Err(AppError::Conflict("setup has already been completed".into()));
    }
    let admin = user::Entity::find().filter(user::Column::Username.eq("admin")).one(&txn).await?;
    let admin = admin.ok_or_else(|| AppError::Conflict("the default admin account no longer exists".into()))?;
    let frees_name = username == "admin" || (username == "demo" && !req.keep_demo);
    if !frees_name && user::Entity::find().filter(user::Column::Username.eq(username)).one(&txn).await?.is_some() {
        return Err(AppError::Conflict(format!("user {username} already exists")));
    }
    let demo = user::Entity::find().filter(user::Column::Username.eq("demo")).one(&txn).await?;
    match (demo, demo_hash) {
        (Some(demo), Some(hash)) => {
            let mut am = demo.into_active_model();
            am.password = Set(hash);
            am.updated_at = Set(now.into());
            am.update(&txn).await?;
        }
        (Some(demo), None) => {
            user_role::Entity::delete_many().filter(user_role::Column::UserId.eq(demo.id)).exec(&txn).await?;
            user::Entity::delete_by_id(demo.id).exec(&txn).await?;
        }
        (None, _) => {}
    }
    // Drop every API token from before setup (JWT sessions alone are not enough).
    crate::entity::api_token::Entity::delete_many().exec(&txn).await?;
    // End every session that may have been issued while the wizard was pending.
    user::Entity::update_many()
        .col_expr(user::Column::TokenVersion, Expr::col(user::Column::TokenVersion).add(1))
        .exec(&txn)
        .await?;
    let admin = user::Entity::find_by_id(admin.id)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::Conflict("the default admin account no longer exists".into()))?;
    let mut am = admin.into_active_model();
    am.username = Set(username.to_owned());
    am.nickname =
        Set(if req.nickname.trim().is_empty() { username.to_owned() } else { req.nickname.trim().to_owned() });
    am.password = Set(hash);
    am.email = Set(crate::api::users::non_empty(req.email));
    am.updated_at = Set(now.into());
    am.update(&txn).await?;
    param::Entity::update_many()
        .col_expr(param::Column::Value, Expr::value(req.site_name.trim()))
        .filter(param::Column::Key.eq("site.name"))
        .exec(&txn)
        .await?;
    txn.commit().await?;
    state.mark_setup_complete();
    state.cache.invalidate();
    ok_empty()
}

#[cfg(test)]
mod tests {
    #[test]
    fn setup_link_survives_base64() {
        assert_eq!(super::setup_link("a+b/c="), "/setup?token=a%2Bb%2Fc%3D");
        assert_eq!(super::setup_link("abc123"), "/setup?token=abc123");
    }
}
