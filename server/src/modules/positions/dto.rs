use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct PositionVo {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub sort: i32,
    pub enabled: bool,
    pub tenant_id: i64,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Deserialize, ToSchema)]
pub struct PositionReq {
    pub name: String,
    pub code: String,
    #[serde(default)]
    pub sort: i32,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}
