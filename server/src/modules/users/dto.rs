use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::api::auth::RoleBrief;

#[derive(Serialize, ToSchema)]
pub struct UserVo {
    pub id: i64,
    pub username: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
    pub enabled: bool,
    pub roles: Vec<RoleBrief>,
    pub tenant_id: i64,
    pub dept_id: Option<i64>,
    pub position_id: Option<i64>,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UserQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches username, nickname, email or phone.
    pub keyword: Option<String>,
    pub enabled: Option<bool>,
    pub role_id: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateUserReq {
    pub username: String,
    pub password: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub enabled: Option<bool>,
    #[serde(default)]
    pub role_ids: Vec<i64>,
    /// The platform may create a user in a tenant; a tenant's users always create in their own.
    #[serde(default)]
    pub tenant_id: Option<i64>,
    pub dept_id: Option<i64>,
    pub position_id: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateUserReq {
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub enabled: bool,
    pub role_ids: Vec<i64>,
    pub dept_id: Option<i64>,
    pub position_id: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct ResetPasswordReq {
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct UsersStatusReq {
    pub ids: Vec<i64>,
    pub enabled: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ImportError {
    /// Spreadsheet row number.
    pub row: usize,
    pub message: String,
}

#[derive(Serialize, ToSchema)]
pub struct ImportResult {
    pub created: usize,
    /// Rows whose username already exists.
    pub skipped: usize,
    pub errors: Vec<ImportError>,
}
