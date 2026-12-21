//! Settings an administrator can change without a restart. Environment variables give the starting
//! values; what is saved here (param `system.config`) overrides them and applies at once.

use axum::{Json, extract::State};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, IntoActiveModel, QueryFilter, Set};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    entity::param,
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

/// The parameter the settings are saved in (also carried by configuration bundles).
pub const KEY: &str = "system.config";

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_config, update_config))
        .routes(routes!(mail_status))
        .routes(routes!(test_mail))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SystemConfig {
    /// Ask for a captcha after this many failed logins; 0 = always, -1 = never.
    pub captcha_after_failures: i64,
    /// Lock a username after this many failed logins; 0 = never.
    pub max_login_failures: u32,
    pub lockout_minutes: u64,
    /// A new sign-in ends the user's other sessions.
    pub single_login: bool,
    /// Lifetime of newly issued sessions.
    pub session_hours: i64,
    /// Largest file the media library accepts.
    pub upload_max_mb: u64,
}

impl SystemConfig {
    pub fn current(state: &AppState) -> Self {
        let sec = state.security();
        Self {
            captcha_after_failures: sec.captcha_after_failures.map_or(-1, i64::from),
            max_login_failures: sec.max_login_failures,
            lockout_minutes: sec.lockout.as_secs().div_ceil(60),
            single_login: sec.single_login,
            session_hours: state.jwt.expire_hours(),
            upload_max_mb: (state.storage.max_bytes() / 1024 / 1024) as u64,
        }
    }

    fn validate(&self) -> Result<(), String> {
        let check = |ok: bool, msg: &str| if ok { Ok(()) } else { Err(msg.to_owned()) };
        check((-1..=20).contains(&self.captcha_after_failures), "captcha: -1 (never) to 20")?;
        check(self.max_login_failures <= 100, "lock after: 0 (never) to 100 failures")?;
        check((1..=1440).contains(&self.lockout_minutes), "lockout: 1 to 1440 minutes")?;
        check((1..=720).contains(&self.session_hours), "session: 1 to 720 hours")?;
        check((1..=4096).contains(&self.upload_max_mb), "upload limit: 1 to 4096 MB")
    }

    fn apply(&self, state: &AppState) {
        {
            let mut sec = state.security.write().expect("security lock");
            sec.captcha_after_failures = u32::try_from(self.captcha_after_failures).ok();
            sec.max_login_failures = self.max_login_failures;
            sec.lockout = std::time::Duration::from_secs(self.lockout_minutes * 60);
            sec.single_login = self.single_login;
        }
        state.jwt.set_expire_hours(self.session_hours);
        state.storage.set_max_bytes(self.upload_max_mb as usize * 1024 * 1024);
    }
}

/// Checks a saved value as [`update_config`] would, for values that arrive another way (bundles).
pub fn check(raw: &str) -> Result<(), String> {
    serde_json::from_str::<SystemConfig>(raw).map_err(|e| e.to_string())?.validate()
}

/// Applies saved settings at startup. A bad saved value is skipped with a warning.
pub async fn load(state: &AppState) -> Result<(), sea_orm::DbErr> {
    let Some(raw) = super::params::get(&state.db, KEY).await? else { return Ok(()) };
    match serde_json::from_str::<SystemConfig>(&raw).map_err(|e| e.to_string()).and_then(|c| c.validate().map(|_| c)) {
        Ok(config) => config.apply(state),
        Err(e) => tracing::warn!(error = %e, "ignoring saved system settings"),
    }
    Ok(())
}

/// Stores `value` as the `system.config` parameter as is: callers validate it first.
pub async fn save(db: &DatabaseConnection, value: String) -> Result<(), sea_orm::DbErr> {
    let now = Utc::now();
    match param::Entity::find().filter(param::Column::Key.eq(KEY)).one(db).await? {
        Some(p) => {
            let mut am = p.into_active_model();
            am.value = Set(value);
            am.updated_at = Set(now.into());
            am.update(db).await?;
        }
        None => {
            param::ActiveModel {
                key: Set(KEY.into()),
                name: Set("System settings".into()),
                value: Set(value),
                description: Set(Some("Edited on the System Settings page".into())),
                public: Set(false),
                created_at: Set(now.into()),
                updated_at: Set(now.into()),
                ..Default::default()
            }
            .insert(db)
            .await?;
        }
    }
    Ok(())
}

/// Current system settings
#[utoipa::path(get, path = "/system/config", tag = "system", security(("bearer" = [])),
    responses((status = 200, body = SystemConfig)))]
async fn get_config(State(state): State<AppState>) -> ApiResult<SystemConfig> {
    ok(SystemConfig::current(&state))
}

/// Change system settings (applies at once)
#[utoipa::path(put, path = "/system/config", tag = "system", request_body = SystemConfig, security(("bearer" = [])))]
async fn update_config(State(state): State<AppState>, Json(config): Json<SystemConfig>) -> ApiResult<()> {
    config.validate().map_err(AppError::bad_request)?;
    save(&state.db, serde_json::to_string(&config).expect("serializes")).await?;
    config.apply(&state);
    state.kv.publish(crate::kv::Event::Settings);
    ok_empty()
}

#[derive(Serialize, ToSchema)]
pub struct MailStatus {
    pub configured: bool,
    /// `host:port`.
    pub host: Option<String>,
    pub from: Option<String>,
}

/// Outgoing mail settings (from `SMTP_*`)
#[utoipa::path(get, path = "/system/mail", tag = "system", security(("bearer" = [])),
    responses((status = 200, body = MailStatus)))]
async fn mail_status(State(state): State<AppState>) -> ApiResult<MailStatus> {
    let m = state.mailer.as_deref();
    ok(MailStatus { configured: m.is_some(), host: m.map(|m| m.host().to_owned()), from: m.map(|m| m.from()) })
}

#[derive(Deserialize, ToSchema)]
pub struct TestMailReq {
    pub to: String,
}

/// Send a test mail; answers with the SMTP error if it fails
#[utoipa::path(post, path = "/system/mail/test", tag = "system", request_body = TestMailReq, security(("bearer" = [])))]
async fn test_mail(State(state): State<AppState>, Json(req): Json<TestMailReq>) -> ApiResult<()> {
    let mailer = state.mailer.as_deref().ok_or_else(|| AppError::bad_request("mail is not set up (SMTP_HOST)"))?;
    let body = "This is a test mail from rusteck. Mail is set up correctly.".to_owned();
    mailer.send(req.to.trim(), "rusteck test mail", body).await.map_err(|e| AppError::bad_request(e.to_string()))?;
    ok_empty()
}
