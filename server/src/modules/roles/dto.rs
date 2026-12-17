use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{AppError, FieldError};

#[derive(Serialize, ToSchema)]
pub struct RoleVo {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    pub data_scope: String,
    pub home_path: String,
    pub user_count: u64,
    pub tenant_id: i64,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Deserialize, ToSchema)]
pub struct RoleReq {
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    /// Page opened after sign-in; defaults to `/dashboard`.
    pub home_path: Option<String>,
    /// For the platform: create the role in this tenant.
    #[serde(default)]
    pub tenant_id: Option<i64>,
}

impl RoleReq {
    pub fn validate(&self) -> Result<(String, String), AppError> {
        let (name, code) = (self.name.trim().to_string(), self.code.trim().to_string());
        let mut fields = Vec::new();
        if name.is_empty() {
            fields.push(FieldError { field: "name".into(), message: "name is required".into() });
        }
        if code.is_empty() {
            fields.push(FieldError { field: "code".into(), message: "code is required".into() });
        }
        if !fields.is_empty() {
            return Err(AppError::validation_msg("name and code are required", fields));
        }
        Ok((name, code))
    }
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct DataScopeBody {
    /// `all`, `roles` or `self`.
    pub scope: String,
    /// With `roles`: users holding these roles are visible.
    #[serde(default)]
    pub role_ids: Vec<i64>,
}
