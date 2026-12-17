use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Serialize, ToSchema)]
pub struct DepartmentVo {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub sort: i32,
    pub enabled: bool,
    pub tenant_id: i64,
    pub created_at: DateTime<FixedOffset>,
}

#[derive(Serialize, ToSchema)]
#[schema(no_recursion)]
pub struct DepartmentNode {
    #[serde(flatten)]
    pub dept: DepartmentVo,
    #[serde(default)]
    pub children: Vec<DepartmentNode>,
}

#[derive(Serialize, ToSchema)]
pub struct DepartmentList {
    pub list: Vec<DepartmentVo>,
    pub tree: Vec<DepartmentNode>,
}

#[derive(Deserialize, ToSchema)]
pub struct DepartmentReq {
    pub name: String,
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub sort: i32,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}
