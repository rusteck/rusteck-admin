use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    error::{ApiResult, ok},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_plugins))
}

#[derive(Serialize, ToSchema)]
pub struct PluginRoute {
    pub method: String,
    pub path: String,
    pub description: String,
    /// `protected` (per-role permission) or `session` (any signed-in user).
    pub tier: String,
}

#[derive(Serialize, ToSchema)]
pub struct PluginVo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub routes: Vec<PluginRoute>,
    /// Paths of the menus it adds.
    pub pages: Vec<String>,
    /// Keys of the job handlers it adds.
    pub jobs: Vec<String>,
}

fn describe(router: OpenApiRouter<AppState>, tier: &str) -> Vec<PluginRoute> {
    let openapi = OpenApiRouter::<AppState>::new().nest("/api", router).into_openapi();
    let mut out = Vec::new();
    for (path, item) in openapi.paths.paths {
        for (method, op) in [("GET", item.get), ("POST", item.post), ("PUT", item.put), ("DELETE", item.delete)] {
            if let Some(op) = op {
                out.push(PluginRoute {
                    method: method.into(),
                    path: path.clone(),
                    description: op.summary.unwrap_or_default(),
                    tier: tier.into(),
                });
            }
        }
    }
    out
}

/// Installed plugins
#[utoipa::path(get, path = "/plugins", tag = "plugins", security(("bearer" = [])),
    responses((status = 200, body = Vec<PluginVo>)))]
async fn list_plugins(State(state): State<AppState>) -> ApiResult<Vec<PluginVo>> {
    ok(state
        .plugins
        .iter()
        .map(|p| {
            let mut routes = describe(p.routes(), "protected");
            routes.extend(describe(p.session_routes(), "session"));
            PluginVo {
                name: p.name().into(),
                version: p.version().into(),
                description: p.description().into(),
                routes,
                pages: p.pages().iter().filter(|pg| pg.component.is_some()).map(|pg| pg.path.to_owned()).collect(),
                jobs: p.jobs().into_iter().map(|h| h.key.to_owned()).collect(),
            }
        })
        .collect())
}
