use axum::{Json, extract::State};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, QueryOrder, Set};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::menus::{MenuNode, build_tree};
use crate::{
    auth::{hash_password, verify_password, verify_password_dummy},
    client::ClientInfo,
    entity::{jwt_blacklist, login_log, menu, role, role_menu, user},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    security::Stale,
    state::AppState,
};

pub fn public_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(login)).routes(routes!(captcha)).routes(routes!(login_options))
}

pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(me))
        .routes(routes!(switch_role))
        .routes(routes!(logout))
        .routes(routes!(unlock))
        .routes(routes!(my_menus))
        .routes(routes!(change_password))
        .routes(routes!(update_profile))
}

#[derive(Deserialize, ToSchema)]
pub struct LoginReq {
    pub username: String,
    pub password: String,
    /// From `GET /auth/captcha`, when the server asks for one.
    pub captcha_id: Option<String>,
    pub captcha: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct LoginResp {
    pub token: String,
    /// Unix timestamp (seconds).
    pub expires_at: i64,
}

async fn log_login(
    state: &AppState,
    client: &ClientInfo,
    username: &str,
    user_id: Option<i64>,
    error: Option<&AppError>,
) {
    let entry = login_log::ActiveModel {
        user_id: Set(user_id),
        username: Set(username.chars().take(64).collect()),
        success: Set(error.is_none()),
        message: Set(error.map_or_else(|| "ok".to_owned(), ToString::to_string)),
        ip: Set(client.ip.clone()),
        user_agent: Set(client.user_agent.clone()),
        created_at: Set(Utc::now().into()),
        ..Default::default()
    };
    if let Err(e) = entry.insert(&state.db).await {
        tracing::warn!(error = %e, "failed to write login log");
    }
}

/// Log in. Answers 428 when a captcha is needed (fetch one and send it along), and 429 while the
/// username or the caller's address is locked after too many failures.
#[utoipa::path(post, path = "/auth/login", tag = "auth", request_body = LoginReq,
    responses((status = 200, body = LoginResp)))]
async fn login(State(state): State<AppState>, client: ClientInfo, Json(req): Json<LoginReq>) -> ApiResult<LoginResp> {
    let username = req.username.trim().to_owned();
    let sec = state.security();
    // Counters, not read-modify-write: each attempt takes its own number before the password is
    // checked, so concurrent guesses can't all see the same count and slip past the limits. The
    // count lives for the lockout from the first failure.
    let user_key = format!("login-fails:{}", username.to_lowercase());
    let ip_key = client.limit_key().map(|ip| format!("login-fails-ip:{ip}"));
    let failures = state.kv.incr(&user_key, sec.lockout).await?.saturating_sub(1);
    let ip_failures = match &ip_key {
        Some(key) => state.kv.incr(key, sec.lockout).await?.saturating_sub(1),
        None => 0,
    };
    let found = user::Entity::find().filter(user::Column::Username.eq(&username)).one(&state.db).await?;
    let user_id = found.as_ref().map(|u| u.id);

    let result = check_login(&state, &req, found, failures, ip_failures).await;
    match &result {
        // A wrong username or password: the attempt stays counted.
        Err(AppError::BadRequest(_)) => {}
        outcome => {
            // Captcha, lockout and other refusals are not password guesses: give the number back.
            // A success clears the username's failures, but not the address's (or an attacker
            // could reset them by signing in to an account of their own).
            if outcome.is_ok() {
                state.kv.delete(&user_key).await?;
            } else {
                state.kv.decr(&user_key).await?;
            }
            if let Some(key) = &ip_key {
                state.kv.decr(key).await?;
            }
        }
    }
    log_login(&state, &client, &username, user_id, result.as_ref().err()).await;
    ok(result?)
}

async fn check_login(
    state: &AppState,
    req: &LoginReq,
    found: Option<user::Model>,
    failures: u64,
    ip_failures: u64,
) -> Result<LoginResp, AppError> {
    // Default admin/demo passwords exist before the wizard runs; never let them sign in yet.
    if state.setup_required().await? {
        return Err(AppError::Forbidden(
            "finish the first-run setup before signing in (see /setup and the server log for the token)".into(),
        ));
    }
    let sec = state.security();
    let minutes = sec.lockout.as_secs().div_ceil(60);
    if sec.max_login_failures > 0 && failures >= u64::from(sec.max_login_failures) {
        return Err(AppError::TooManyRequests(format!("too many failed logins; try again in {minutes} minutes")));
    }
    if sec.max_ip_login_failures > 0 && ip_failures >= u64::from(sec.max_ip_login_failures) {
        return Err(AppError::TooManyRequests(format!(
            "too many failed logins from this address; try again in {minutes} minutes"
        )));
    }
    if sec.captcha_after_failures.is_some_and(|after| failures >= u64::from(after)) {
        let expected = match req.captcha_id.as_deref() {
            Some(id) => state.kv.take::<String>(&format!("captcha:{id}")).await?,
            None => None,
        };
        match (expected, req.captcha.as_deref()) {
            (Some(expected), Some(given)) if expected.eq_ignore_ascii_case(given.trim()) => {}
            (_, None) => return Err(AppError::CaptchaRequired("captcha required".into())),
            _ => return Err(AppError::CaptchaRequired("wrong captcha".into())),
        }
    }
    let invalid = || AppError::bad_request("invalid username or password");
    // An unknown username costs the same hashing as a wrong password: no timing difference.
    let Some(user) = found else {
        verify_password_dummy(&req.password).await;
        return Err(invalid());
    };
    if !verify_password(&req.password, &user.password).await {
        return Err(invalid());
    }
    if !user.enabled {
        return Err(AppError::Forbidden("account is disabled".into()));
    }
    if let (Some(why), _) = crate::tenant::standing(&state.db, user.tenant_id).await? {
        return Err(AppError::Forbidden(why.into()));
    }
    let mut version = user.token_version;
    if sec.single_login {
        version += 1;
        let mut am = user.clone().into_active_model();
        am.token_version = Set(version);
        am.update(&state.db).await?;
        state.cache.invalidate_for(Stale::User(user.id));
    }
    let issued = state.jwt.issue(user.id, &user.username, version)?;
    Ok(LoginResp { token: issued.token, expires_at: issued.expires_at })
}

#[derive(Serialize, ToSchema)]
pub struct Captcha {
    pub id: String,
    /// `data:image/png;base64,…`
    pub image: String,
}

/// Captchas one client address may fetch per minute: a person needs a few, a script filling the
/// store needs millions.
pub const CAPTCHAS_PER_MINUTE: u64 = 30;

/// New captcha image (valid 5 minutes, single use); 429 past [`CAPTCHAS_PER_MINUTE`] per address
#[utoipa::path(get, path = "/auth/captcha", tag = "auth", responses((status = 200, body = Captcha)))]
async fn captcha(State(state): State<AppState>, client: ClientInfo) -> ApiResult<Captcha> {
    if let Some(ip) = client.limit_key()
        && state.kv.incr(&format!("captcha-rate:{ip}"), std::time::Duration::from_secs(60)).await? > CAPTCHAS_PER_MINUTE
    {
        return Err(AppError::TooManyRequests("too many captchas requested; try again in a minute".into()));
    }
    use captcha::{
        Captcha as Image,
        filters::{Noise, Wave},
    };
    // Drawn before the first await: the image isn't Send.
    let (answer, image) = {
        let mut c = Image::new();
        c.add_chars(4).apply_filter(Noise::new(0.3)).apply_filter(Wave::new(2.0, 16.0)).view(160, 56);
        let answer = c.chars_as_string();
        let image = c.as_base64().ok_or_else(|| AppError::Internal(anyhow::anyhow!("captcha encoding failed")))?;
        (answer, image)
    };
    let id = uuid::Uuid::new_v4().simple().to_string();
    state.kv.set(&format!("captcha:{id}"), &answer, std::time::Duration::from_secs(300)).await?;
    ok(Captcha { id, image: format!("data:image/png;base64,{image}") })
}

#[derive(Serialize, ToSchema)]
pub struct LoginOptions {
    /// Show a captcha on the first attempt already.
    pub captcha_always: bool,
    /// Mail is set up, so "forgot password" works.
    pub password_reset: bool,
    /// A public demo (`DEMO_MODE`): show the demo accounts.
    pub demo: bool,
    /// The accounts to show (`DEMO_ACCOUNTS`); empty unless `demo`.
    pub demo_accounts: Vec<crate::state::DemoAccount>,
}

/// What the login form should show
#[utoipa::path(get, path = "/auth/options", tag = "auth", responses((status = 200, body = LoginOptions)))]
async fn login_options(State(state): State<AppState>) -> ApiResult<LoginOptions> {
    ok(LoginOptions {
        captcha_always: state.security().captcha_after_failures == Some(0),
        password_reset: state.mailer.is_some(),
        demo: state.demo,
        demo_accounts: state.demo_accounts.as_ref().clone(),
    })
}

/// Log out: ends this token
#[utoipa::path(post, path = "/auth/logout", tag = "auth", security(("bearer" = [])))]
async fn logout(State(state): State<AppState>, current: CurrentUser) -> ApiResult<()> {
    let expires_at = chrono::DateTime::from_timestamp(current.token_expires_at, 0).unwrap_or_else(Utc::now);
    jwt_blacklist::ActiveModel {
        jti: Set(current.token_id.clone()),
        user_id: Set(current.id),
        expires_at: Set(expires_at.into()),
    }
    .insert(&state.db)
    .await?;
    state.cache.mark_revoked(&current.token_id);
    ok_empty()
}

/// Ends every session of `user_id` (after a password change or reset).
pub async fn end_sessions(state: &AppState, user: user::Model) -> Result<(), AppError> {
    let (id, version) = (user.id, user.token_version + 1);
    let mut am = user.into_active_model();
    am.token_version = Set(version);
    am.update(&state.db).await?;
    state.cache.invalidate_for(Stale::User(id));
    Ok(())
}

#[derive(Serialize, ToSchema)]
pub struct RoleBrief {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub home_path: String,
}

#[derive(Serialize, ToSchema)]
pub struct Me {
    pub id: i64,
    pub username: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
    /// Every role the user holds.
    pub roles: Vec<RoleBrief>,
    /// The role the user acts as; `None` acts with all roles.
    pub active_role_id: Option<i64>,
    /// Page to open after sign-in.
    pub home: String,
    pub is_admin: bool,
    /// 0 for the platform.
    pub tenant_id: i64,
    /// The tenant's name, for a tenant's users.
    pub tenant_name: Option<String>,
    /// Button codes granted through the user's roles. Admins hold every code and get them all.
    pub permissions: Vec<String>,
}

/// Current user
#[utoipa::path(get, path = "/auth/me", tag = "auth", security(("bearer" = [])),
    responses((status = 200, body = Me)))]
async fn me(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Me> {
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    let roles: Vec<RoleBrief> = role::Entity::find()
        .filter(role::Column::Id.is_in(current.all_role_ids.clone()))
        .order_by_asc(role::Column::Id)
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| RoleBrief { id: r.id, name: r.name, code: r.code, home_path: r.home_path })
        .collect();
    let home = roles
        .iter()
        .find(|r| Some(r.id) == current.active_role_id)
        .or_else(|| roles.first())
        .map_or_else(|| "/dashboard".to_owned(), |r| r.home_path.clone());
    let mut buttons = menu::Entity::find().filter(menu::Column::Permission.is_not_null());
    if !current.is_admin {
        let granted = role_menu::Entity::find()
            .filter(role_menu::Column::RoleId.is_in(current.role_ids.clone()))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|rm| rm.menu_id);
        buttons = buttons.filter(menu::Column::Id.is_in(granted));
    }
    let permissions = buttons.all(&state.db).await?.into_iter().filter_map(|m| m.permission).collect();
    let tenant_name = match crate::tenant::scope(&current) {
        Some(t) => crate::entity::tenant::Entity::find_by_id(t).one(&state.db).await?.map(|t| t.name),
        None => None,
    };
    ok(Me {
        tenant_id: current.tenant_id,
        tenant_name,
        id: u.id,
        username: u.username,
        nickname: u.nickname,
        email: u.email,
        phone: u.phone,
        avatar: u.avatar,
        roles,
        active_role_id: current.active_role_id,
        home,
        is_admin: current.is_admin,
        permissions,
    })
}

/// Menu tree of the current user
#[utoipa::path(get, path = "/auth/menus", tag = "auth", security(("bearer" = [])),
    responses((status = 200, body = Vec<MenuNode>)))]
async fn my_menus(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Vec<MenuNode>> {
    // Buttons are not navigation; their codes come with /auth/me.
    let all = menu::Entity::find()
        .filter(menu::Column::Permission.is_null())
        .order_by_asc(menu::Column::Sort)
        .order_by_asc(menu::Column::Id)
        .all(&state.db)
        .await?;
    if current.is_admin {
        return ok(build_tree(all));
    }
    let granted: std::collections::HashSet<i64> = role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.is_in(current.role_ids.clone()))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|rm| rm.menu_id)
        .collect();
    // Keep granted menus plus their ancestors, so a granted page is never orphaned.
    let parent_of: std::collections::HashMap<i64, i64> = all.iter().map(|m| (m.id, m.parent_id)).collect();
    let mut visible = std::collections::HashSet::new();
    for &id in &granted {
        let mut cur = id;
        while cur != 0 && visible.insert(cur) {
            cur = parent_of.get(&cur).copied().unwrap_or(0);
        }
    }
    ok(build_tree(all.into_iter().filter(|m| visible.contains(&m.id)).collect()))
}

#[derive(Deserialize, ToSchema)]
pub struct UnlockReq {
    pub password: String,
}

/// Wrong passwords one user may enter on the lock screen within the lockout window before
/// [`unlock`] refuses even the right one (429); the web app signs out well before that.
pub const UNLOCK_MAX_FAILURES: u64 = 10;

/// Unlock the screen: checks the signed-in user's password and keeps the current token.
///
/// Not a sign-in: no login log entry, the username's login failures and captcha are left alone,
/// and with single sign-in other sessions live on. Wrong passwords answer 400 and are limited per
/// user ([`UNLOCK_MAX_FAILURES`] within the lockout window, then 429).
#[utoipa::path(post, path = "/auth/unlock", tag = "auth", security(("bearer" = [])), request_body = UnlockReq,
    responses((status = 204, description = "password correct")))]
async fn unlock(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<UnlockReq>,
) -> Result<axum::http::StatusCode, AppError> {
    // The lock screen belongs to a browser session; an API token has no screen to unlock.
    if current.via_api_token() {
        return Err(AppError::Forbidden("API tokens cannot unlock a session".into()));
    }
    // Counted before the check, like login failures, so concurrent guesses can't share one count.
    let key = format!("unlock-fails:{}", current.id);
    let failures = state.kv.incr(&key, state.security().lockout).await?.saturating_sub(1);
    if failures >= UNLOCK_MAX_FAILURES {
        state.kv.decr(&key).await?;
        return Err(AppError::TooManyRequests("too many wrong passwords; sign in again".into()));
    }
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    if !verify_password(&req.password, &u.password).await {
        return Err(AppError::bad_request("wrong password"));
    }
    state.kv.delete(&key).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePasswordReq {
    pub old_password: String,
    pub new_password: String,
}

/// Change own password
#[utoipa::path(put, path = "/auth/password", tag = "auth", security(("bearer" = [])),
    request_body = ChangePasswordReq)]
async fn change_password(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<ChangePasswordReq>,
) -> ApiResult<()> {
    // A leaked API token must not be able to take the account over.
    if current.via_api_token() {
        return Err(AppError::Forbidden("API tokens cannot change the password".into()));
    }
    crate::auth::validate_password(&req.new_password).map_err(AppError::bad_request)?;
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    if !verify_password(&req.old_password, &u.password).await {
        return Err(AppError::bad_request("old password is incorrect"));
    }
    let mut am = u.into_active_model();
    am.password = Set(hash_password(&req.new_password).await?);
    am.updated_at = Set(Utc::now().into());
    let u = am.update(&state.db).await?;
    // Every session ends, this one too: the client signs in again with the new password.
    end_sessions(&state, u).await?;
    ok_empty()
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateProfileReq {
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
}

/// Update own profile
#[utoipa::path(put, path = "/auth/profile", tag = "auth", security(("bearer" = [])),
    request_body = UpdateProfileReq)]
async fn update_profile(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<UpdateProfileReq>,
) -> ApiResult<()> {
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    let mut am = u.into_active_model();
    am.nickname = Set(req.nickname.trim().to_string());
    am.email = Set(super::users::non_empty(req.email));
    am.phone = Set(super::users::non_empty(req.phone));
    am.avatar = Set(super::users::non_empty(req.avatar));
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

#[derive(Deserialize, ToSchema)]
pub struct SwitchRoleReq {
    /// One of the caller's roles, or `null` to act with all of them.
    pub role_id: Option<i64>,
}

/// Act as one of your roles
#[utoipa::path(put, path = "/auth/role", tag = "auth", request_body = SwitchRoleReq, security(("bearer" = [])))]
async fn switch_role(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<SwitchRoleReq>,
) -> ApiResult<()> {
    if let Some(role_id) = req.role_id
        && !current.all_role_ids.contains(&role_id)
    {
        return Err(AppError::Forbidden("you do not hold that role".into()));
    }
    let u = user::Entity::find_by_id(current.id).one(&state.db).await?.ok_or(AppError::Unauthorized)?;
    let mut am = u.into_active_model();
    am.active_role_id = Set(req.role_id);
    am.update(&state.db).await?;
    state.cache.invalidate_for(Stale::User(current.id));
    ok_empty()
}
