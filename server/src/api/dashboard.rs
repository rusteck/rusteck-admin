use axum::extract::State;
use sea_orm::{EntityTrait, PaginatorTrait};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    entity::{api, menu, operation_log, role, user},
    error::{ApiResult, ok},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(stats))
}

#[derive(Serialize, ToSchema)]
pub struct Stats {
    pub users: u64,
    pub roles: u64,
    pub menus: u64,
    pub apis: u64,
    pub operation_logs: u64,
}

/// Dashboard counters
#[utoipa::path(get, path = "/dashboard/stats", tag = "dashboard", security(("bearer" = [])),
    responses((status = 200, body = Stats)))]
async fn stats(State(state): State<AppState>) -> ApiResult<Stats> {
    let db = &state.db;
    ok(Stats {
        users: user::Entity::find().count(db).await?,
        roles: role::Entity::find().count(db).await?,
        menus: menu::Entity::find().count(db).await?,
        apis: api::Entity::find().count(db).await?,
        operation_logs: operation_log::Entity::find().count(db).await?,
    })
}
