use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::AppError;

#[derive(Deserialize, ToSchema)]
#[schema(as = __PASCAL__Req)]
pub struct Req {
__REQ_FIELDS__}

impl Req {
    pub fn validate(&self) -> Result<(), AppError> {
__VALIDATE__        Ok(())
    }
}

/// List filters, besides the keyword.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Filters {
__FILTER_FIELDS__}

#[derive(Serialize, ToSchema)]
#[schema(as = __PASCAL__Option)]
pub struct OptionItem {
    pub value: i64,
    pub label: String,
}