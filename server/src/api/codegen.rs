use axum::{
    Json,
    extract::{Path, Query, State},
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
        .routes(routes!(list_templates))
        .routes(routes!(save_template, reset_template))
        .routes(routes!(list_extras))
        .routes(routes!(save_extra, delete_extra))
}

/// The templates in effect: the checkout's overrides, else the built-ins.
fn templates(state: &AppState) -> codegen::Templates {
    codegen::Templates::load(state.codegen_root.as_deref().map(|r| r.as_path()))
}

#[derive(Serialize, ToSchema)]
pub struct TemplateInfo {
    /// Built-in templates under `server/src/codegen/templates/` (e.g. `mod.rs.tpl`, `service.rs.tpl`).
    pub name: String,
    pub builtin: String,
    /// The checkout's override, if any.
    pub custom: Option<String>,
    /// Placeholders the generator fills in this template.
    pub placeholders: Vec<String>,
    /// Placeholders the override leaves out: that content won't be generated.
    pub missing: Vec<String>,
    /// Placeholders in the override the generator doesn't know: they stay as written.
    pub unknown: Vec<String>,
}

fn template_info(root: Option<&std::path::Path>, name: &str) -> TemplateInfo {
    let builtin = codegen::builtin(name).expect("known template");
    let custom = root.and_then(|r| std::fs::read_to_string(r.join(codegen::OVERRIDE_DIR).join(name)).ok());
    let known = codegen::placeholders(builtin);
    let used = custom.as_deref().map(codegen::placeholders).unwrap_or_else(|| known.clone());
    TemplateInfo {
        name: name.to_owned(),
        builtin: builtin.to_owned(),
        missing: known.iter().filter(|p| !used.contains(p)).cloned().collect(),
        unknown: used.iter().filter(|p| !known.contains(p)).cloned().collect(),
        placeholders: known,
        custom,
    }
}

fn template_name(name: &str) -> Result<&'static str, AppError> {
    codegen::TEMPLATE_NAMES.into_iter().find(|n| *n == name).ok_or_else(|| AppError::not_found("template"))
}

fn override_path(state: &AppState, name: &str) -> Result<std::path::PathBuf, AppError> {
    let root = state
        .codegen_root
        .as_deref()
        .ok_or_else(|| AppError::bad_request("set CODEGEN_ROOT to keep custom templates"))?;
    Ok(root.join(codegen::OVERRIDE_DIR).join(template_name(name)?))
}

/// The generator's templates, with the checkout's overrides
#[utoipa::path(get, path = "/codegen/templates", tag = "codegen", security(("bearer" = [])),
    responses((status = 200, body = Vec<TemplateInfo>)))]
async fn list_templates(State(state): State<AppState>) -> ApiResult<Vec<TemplateInfo>> {
    let root = state.codegen_root.as_deref().map(|r| r.as_path());
    ok(codegen::TEMPLATE_NAMES.iter().map(|n| template_info(root, n)).collect())
}

#[derive(serde::Deserialize, ToSchema)]
pub struct TemplateBody {
    pub content: String,
}

/// Override a template in the checkout (`server/codegen-templates/`)
#[utoipa::path(put, path = "/codegen/templates/{name}", tag = "codegen", request_body = TemplateBody, security(("bearer" = [])),
    responses((status = 200, body = TemplateInfo)))]
async fn save_template(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<TemplateBody>,
) -> ApiResult<TemplateInfo> {
    let path = override_path(&state, &name)?;
    if body.content.trim().is_empty() || body.content.len() > 256 * 1024 {
        return Err(AppError::bad_request("a template must be 1 byte to 256 KB"));
    }
    tokio::fs::create_dir_all(path.parent().expect("has a parent")).await.map_err(AppError::internal)?;
    tokio::fs::write(&path, body.content).await.map_err(AppError::internal)?;
    ok(template_info(state.codegen_root.as_deref().map(|r| r.as_path()), &name))
}

/// Drop a template override, back to the built-in
#[utoipa::path(delete, path = "/codegen/templates/{name}", tag = "codegen", security(("bearer" = [])),
    responses((status = 200, body = TemplateInfo)))]
async fn reset_template(State(state): State<AppState>, Path(name): Path<String>) -> ApiResult<TemplateInfo> {
    let path = override_path(&state, &name)?;
    match tokio::fs::remove_file(&path).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(AppError::internal(e)),
    }
    ok(template_info(state.codegen_root.as_deref().map(|r| r.as_path()), &name))
}

#[derive(Serialize, ToSchema)]
pub struct ExtrasInfo {
    pub list: Vec<codegen::Extra>,
    /// Placeholders an extra template may use.
    pub placeholders: Vec<String>,
    /// Folders a target path must be inside.
    pub roots: Vec<String>,
}

fn extras_info(state: &AppState) -> ExtrasInfo {
    ExtrasInfo {
        list: state.codegen_root.as_deref().map(|r| codegen::Extra::load_all(r)).unwrap_or_default(),
        placeholders: codegen::EXTRA_PLACEHOLDERS.iter().map(|p| (*p).to_owned()).collect(),
        roots: codegen::EXTRA_ROOTS.iter().map(|p| (*p).to_owned()).collect(),
    }
}

fn extra_path(state: &AppState, id: &str) -> Result<std::path::PathBuf, AppError> {
    let root = state
        .codegen_root
        .as_deref()
        .ok_or_else(|| AppError::bad_request("set CODEGEN_ROOT to keep custom templates"))?;
    if !codegen::Extra::valid_id(id) {
        return Err(AppError::bad_request("a template id is 1–64 letters, digits, - or _"));
    }
    Ok(root.join(codegen::OVERRIDE_DIR).join(codegen::EXTRA_DIR).join(format!("{id}.tpl")))
}

/// Extra templates: each generates one more file per feature
#[utoipa::path(get, path = "/codegen/extra-templates", tag = "codegen", security(("bearer" = [])),
    responses((status = 200, body = ExtrasInfo)))]
async fn list_extras(State(state): State<AppState>) -> ApiResult<ExtrasInfo> {
    ok(extras_info(&state))
}

#[derive(serde::Deserialize, ToSchema)]
pub struct ExtraBody {
    pub target: String,
    pub content: String,
}

/// Create or replace an extra template (`server/codegen-templates/extra/{id}.tpl`)
#[utoipa::path(put, path = "/codegen/extra-templates/{id}", tag = "codegen", request_body = ExtraBody, security(("bearer" = [])),
    responses((status = 200, body = ExtrasInfo)))]
async fn save_extra(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ExtraBody>,
) -> ApiResult<ExtrasInfo> {
    let path = extra_path(&state, &id)?;
    let target = body.target.trim();
    codegen::Extra::check_target(target).map_err(AppError::bad_request)?;
    if body.content.len() > 256 * 1024 {
        return Err(AppError::bad_request("a template must be at most 256 KB"));
    }
    let extra = codegen::Extra { id, target: target.to_owned(), content: body.content };
    tokio::fs::create_dir_all(path.parent().expect("has a parent")).await.map_err(AppError::internal)?;
    tokio::fs::write(&path, extra.to_file()).await.map_err(AppError::internal)?;
    ok(extras_info(&state))
}

/// Delete an extra template
#[utoipa::path(delete, path = "/codegen/extra-templates/{id}", tag = "codegen", security(("bearer" = [])),
    responses((status = 200, body = ExtrasInfo)))]
async fn delete_extra(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<ExtrasInfo> {
    let path = extra_path(&state, &id)?;
    match tokio::fs::remove_file(&path).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(AppError::internal(e)),
    }
    ok(extras_info(&state))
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
    /// Installed plugins a field can point at (they list their records as options).
    pub relatable: Vec<String>,
    /// Aliases of the extra databases (`DATABASE_URL_<ALIAS>`) a table can go to.
    pub databases: Vec<String>,
}

/// Installed plugins with an options endpoint (all generated ones).
fn relatable(state: &AppState) -> Vec<String> {
    let routes = state.protected_routes.get().map(Vec::as_slice).unwrap_or_default();
    state
        .plugins
        .iter()
        .map(|p| p.name().to_owned())
        .filter(|n| {
            let path = format!("/api/plugins/{n}/options");
            routes.iter().any(|r| r.path == path)
        })
        .collect()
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
        relatable: relatable(&state),
        databases: state.databases.keys().cloned().collect(),
    })
}

fn check(state: &AppState, spec: &Spec) -> Result<(), AppError> {
    spec.validate().map_err(AppError::bad_request)?;
    let can_point_at = relatable(state);
    for target in spec.relations() {
        if target != spec.name && !can_point_at.iter().any(|p| p == target) {
            return Err(AppError::bad_request(format!(
                "relation {target}: not an installed generated plugin (it needs /plugins/{target}/options)"
            )));
        }
    }
    if let Some(alias) = spec.alias()
        && !state.databases.contains_key(alias)
    {
        return Err(AppError::bad_request(format!(
            "database {alias} is not configured: set DATABASE_URL_{}",
            alias.to_ascii_uppercase()
        )));
    }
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
    ok(codegen::render_with(&spec, &templates(&state)))
}

/// Write a spec's files into the checkout and register the plugin
#[utoipa::path(post, path = "/codegen/write", tag = "codegen", request_body = Spec, security(("bearer" = [])),
    responses((status = 200, body = Vec<String>)))]
async fn write(State(state): State<AppState>, Json(spec): Json<Spec>) -> ApiResult<Vec<String>> {
    let root = state.codegen_root.clone().ok_or_else(|| AppError::bad_request("set CODEGEN_ROOT to write files"))?;
    check(&state, &spec)?;
    let files = codegen::render_with(&spec, &templates(&state));
    let paths = files.iter().map(|f| f.path.clone()).collect();
    tokio::task::spawn_blocking(move || codegen::write(&root, &spec, &files))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::Conflict)?;
    ok(paths)
}

#[derive(Debug, serde::Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveQuery {
    /// Also drop the plugin's table and its data.
    #[serde(default)]
    pub drop_table: bool,
}

/// Delete a generated plugin: its source, menu entries and API records; its table only when
/// asked. The running server keeps the plugin until it is rebuilt.
#[utoipa::path(delete, path = "/codegen/{name}", tag = "codegen", params(RemoveQuery), security(("bearer" = [])))]
async fn remove(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(q): Query<RemoveQuery>,
) -> ApiResult<()> {
    let root = state.codegen_root.clone().ok_or_else(|| AppError::bad_request("set CODEGEN_ROOT to remove files"))?;
    let table = codegen::table_of(&root, &name);
    let plugin = name.clone();
    tokio::task::spawn_blocking(move || codegen::remove(&root, &plugin))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::bad_request)?;
    forget(&state, &name, table.filter(|_| q.drop_table).as_deref()).await?;
    state.cache.invalidate();
    ok(())
}

/// Removes what a plugin added to the database.
async fn forget(state: &AppState, name: &str, drop_table: Option<&str>) -> Result<(), AppError> {
    use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, TransactionTrait};

    use crate::entity::{api, menu, role_api, role_menu};
    let txn = state.db.begin().await?;
    let component = format!("plugins/{name}/index");
    let pages = menu::Entity::find().filter(menu::Column::Component.eq(component)).all(&txn).await?;
    for page in pages {
        let buttons = menu::Entity::find().filter(menu::Column::ParentId.eq(page.id)).all(&txn).await?;
        let ids: Vec<i64> = buttons.iter().map(|b| b.id).chain([page.id]).collect();
        role_menu::Entity::delete_many().filter(role_menu::Column::MenuId.is_in(ids.clone())).exec(&txn).await?;
        menu::Entity::delete_many().filter(menu::Column::Id.is_in(ids)).exec(&txn).await?;
    }
    let apis = api::Entity::find()
        .filter(api::Column::Path.like(super::like_prefix(&format!("/api/plugins/{name}/"))))
        .all(&txn)
        .await?;
    let ids: Vec<i64> = apis.iter().map(|a| a.id).collect();
    role_api::Entity::delete_many().filter(role_api::Column::ApiId.is_in(ids.clone())).exec(&txn).await?;
    api::Entity::delete_many().filter(api::Column::Id.is_in(ids)).exec(&txn).await?;
    if let Some(table) = drop_table {
        let stmt =
            sea_orm::sea_query::Table::drop().table(sea_orm::sea_query::Alias::new(table)).if_exists().to_owned();
        txn.execute(&stmt).await?;
    }
    txn.commit().await?;
    Ok(())
}

/// Database tables
#[utoipa::path(get, path = "/codegen/tables", tag = "codegen", params(DbQuery), security(("bearer" = [])),
    responses((status = 200, body = Vec<String>)))]
async fn tables(State(state): State<AppState>, Query(q): Query<DbQuery>) -> ApiResult<Vec<String>> {
    ok(introspect::tables(db_of(&state, &q)?).await?)
}

#[derive(serde::Deserialize, utoipa::IntoParams)]
pub struct DbQuery {
    /// An extra database's alias; the main one when absent.
    pub database: Option<String>,
}

fn db_of<'a>(state: &'a AppState, q: &DbQuery) -> Result<&'a sea_orm::DatabaseConnection, AppError> {
    match q.database.as_deref().filter(|d| !d.is_empty()) {
        None => Ok(&state.db),
        Some(alias) => state.databases.get(alias).ok_or_else(|| AppError::not_found("database")),
    }
}

/// A spec read from an existing table
#[utoipa::path(get, path = "/codegen/tables/{table}", tag = "codegen", params(DbQuery), security(("bearer" = [])),
    responses((status = 200, body = introspect::Imported)))]
async fn import_table(
    State(state): State<AppState>,
    Path(table): Path<String>,
    Query(q): Query<DbQuery>,
) -> ApiResult<introspect::Imported> {
    match introspect::import(db_of(&state, &q)?, &table).await? {
        None => Err(AppError::not_found("table")),
        Some(Err(e)) => Err(AppError::bad_request(e)),
        Some(Ok(mut imported)) => {
            imported.spec.database = q.database.filter(|d| !d.is_empty());
            ok(imported)
        }
    }
}
