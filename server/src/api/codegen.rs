use axum::{
    Json,
    extract::{Path, State},
};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    codegen::{self, GeneratedFile, Spec, introspect},
    error::{ApiResult, AppError, ok},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(info))
        .routes(routes!(preview))
        .routes(routes!(write))
        .routes(routes!(remove))
        .routes(routes!(tables))
        .routes(routes!(import_table))
}

#[derive(Serialize, ToSchema)]
pub struct CodegenInfo {
    /// Whether files can be written (`CODEGEN_ROOT` is set).
    pub writable: bool,
    pub root: Option<String>,
    /// Plugins the generator wrote that are still in the source tree.
    pub generated: Vec<String>,
    /// Plugins compiled into the running server.
    pub installed: Vec<String>,
}

/// Generator status
#[utoipa::path(get, path = "/codegen", tag = "codegen", security(("bearer" = [])),
    responses((status = 200, body = CodegenInfo)))]
async fn info(State(state): State<AppState>) -> ApiResult<CodegenInfo> {
    let root = state.codegen_root.as_deref();
    ok(CodegenInfo {
        writable: root.is_some(),
        root: root.map(|r| r.display().to_string()),
        generated: root.map(|r| codegen::generated(r)).unwrap_or_default(),
        installed: state.plugins.iter().map(|p| p.name().to_owned()).collect(),
    })
}

fn check(state: &AppState, spec: &Spec) -> Result<(), AppError> {
    spec.validate().map_err(AppError::bad_request)?;
    if state.plugins.iter().any(|p| p.name() == spec.name) {
        return Err(AppError::Conflict(format!("plugin {} is already installed", spec.name)));
    }
    Ok(())
}

/// Render the files for a spec
#[utoipa::path(post, path = "/codegen/preview", tag = "codegen", request_body = Spec, security(("bearer" = [])),
    responses((status = 200, body = Vec<GeneratedFile>)))]
async fn preview(State(state): State<AppState>, Json(spec): Json<Spec>) -> ApiResult<Vec<GeneratedFile>> {
    check(&state, &spec)?;
    ok(codegen::render(&spec))
}

/// Write a spec's files into the checkout and register the plugin
#[utoipa::path(post, path = "/codegen/write", tag = "codegen", request_body = Spec, security(("bearer" = [])),
    responses((status = 200, body = Vec<String>)))]
async fn write(State(state): State<AppState>, Json(spec): Json<Spec>) -> ApiResult<Vec<String>> {
    let root = state.codegen_root.clone().ok_or_else(|| AppError::bad_request("set CODEGEN_ROOT to write files"))?;
    check(&state, &spec)?;
    let files = codegen::render(&spec);
    let paths = files.iter().map(|f| f.path.clone()).collect();
    tokio::task::spawn_blocking(move || codegen::write(&root, &spec, &files))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::Conflict)?;
    ok(paths)
}

/// Delete a generated plugin's source (its table and menus stay)
#[utoipa::path(delete, path = "/codegen/{name}", tag = "codegen", security(("bearer" = [])))]
async fn remove(State(state): State<AppState>, Path(name): Path<String>) -> ApiResult<()> {
    let root = state.codegen_root.clone().ok_or_else(|| AppError::bad_request("set CODEGEN_ROOT to remove files"))?;
    tokio::task::spawn_blocking(move || codegen::remove(&root, &name))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::bad_request)?;
    ok(())
}

/// Database tables
#[utoipa::path(get, path = "/codegen/tables", tag = "codegen", security(("bearer" = [])),
    responses((status = 200, body = Vec<String>)))]
async fn tables(State(state): State<AppState>) -> ApiResult<Vec<String>> {
    ok(introspect::tables(&state.db).await?)
}

/// A spec read from an existing table
#[utoipa::path(get, path = "/codegen/tables/{table}", tag = "codegen", security(("bearer" = [])),
    responses((status = 200, body = introspect::Imported)))]
async fn import_table(State(state): State<AppState>, Path(table): Path<String>) -> ApiResult<introspect::Imported> {
    match introspect::import(&state.db, &table).await? {
        None => Err(AppError::not_found("table")),
        Some(Err(e)) => Err(AppError::bad_request(e)),
        Some(Ok(imported)) => ok(imported),
    }
}
