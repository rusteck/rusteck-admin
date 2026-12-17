use axum::{
    extract::{Multipart, Path, State},
    http::header,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    codegen::package::{self, Manifest},
    error::{ApiResult, AppError, ok},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_plugins)).routes(routes!(package_plugin)).merge(
        OpenApiRouter::new()
            .routes(routes!(import_plugin))
            .layer(axum::extract::DefaultBodyLimit::max(package::MAX_PACKAGE + 64 * 1024)),
    )
}

fn checkout(state: &AppState) -> Result<std::path::PathBuf, AppError> {
    state
        .codegen_root
        .as_deref()
        .cloned()
        .ok_or_else(|| AppError::bad_request("set CODEGEN_ROOT to package or import plugins (development only)"))
}

/// Download a plugin's source as a package (zip)
#[utoipa::path(get, path = "/plugins/{name}/package", tag = "plugins", security(("bearer" = [])),
    responses((status = 200, content_type = "application/zip", body = Vec<u8>)))]
async fn package_plugin(State(state): State<AppState>, Path(name): Path<String>) -> Result<Response, AppError> {
    let root = checkout(&state)?;
    let installed = state.plugins.iter().find(|p| p.name() == name);
    let manifest = Manifest {
        version: installed.map(|p| p.version().to_owned()).unwrap_or_else(|| "0.1.0".into()),
        description: installed.map(|p| p.description().to_owned()).unwrap_or_default(),
        name,
    };
    let bytes = tokio::task::spawn_blocking(move || package::pack(&root, &manifest).map(|b| (b, manifest)))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::bad_request)?;
    let (bytes, manifest) = bytes;
    let filename = format!("{}-{}.zip", manifest.name, manifest.version);
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\"")),
        ],
        bytes,
    )
        .into_response())
}

/// Install a plugin package into the checkout (multipart, field `file`); rebuild to load it
#[utoipa::path(post, path = "/plugins/import", tag = "plugins", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", content = String),
    responses((status = 200, body = Manifest)))]
async fn import_plugin(State(state): State<AppState>, mut form: Multipart) -> ApiResult<Manifest> {
    let root = checkout(&state)?;
    let mut bytes = None;
    while let Some(field) = form.next_field().await.map_err(|e| AppError::bad_request(e.body_text()))? {
        if field.name() == Some("file") {
            bytes = Some(field.bytes().await.map_err(|e| AppError::bad_request(e.body_text()))?);
        }
    }
    let bytes = bytes.ok_or_else(|| AppError::bad_request("no file in the request"))?;
    if state.plugins.iter().any(|p| package::read(&bytes).is_ok_and(|(m, _)| m.name == p.name())) {
        return Err(AppError::Conflict("a plugin with that name is already installed".into()));
    }
    let manifest = tokio::task::spawn_blocking(move || package::install(&root, &bytes))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::bad_request)?;
    tracing::info!(plugin = %manifest.name, "plugin package installed; rebuild the server to load it");
    ok(manifest)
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
