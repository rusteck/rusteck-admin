//! Export templates: spreadsheet layouts for any table, set up from the admin instead of in code.
//!
//! A template names a table, the columns to put in the sheet (with headers), optional filters
//! taken from the request's query string, and whether the same layout may be imported. Every
//! table and column name is checked against the live schema before it reaches SQL, and values
//! are always bound parameters. Secrets (password hashes, tokens) can't be exported.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Multipart, Path, Query, State},
};
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseBackend, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, QueryResult, Set, Statement, TransactionTrait, Value,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery};
use crate::{
    codegen::{
        Kind,
        introspect::{self, Col},
        is_ident,
    },
    entity::export_template,
    error::{ApiResult, AppError, ok, ok_empty},
    excel::{self, Cell, Xlsx},
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_templates, create_template, delete_templates))
        .routes(routes!(update_template))
        .routes(routes!(list_tables))
        .routes(routes!(table_columns))
        .routes(routes!(export_rows))
        .routes(routes!(sample_sheet))
        .routes(routes!(import_rows))
}

/// For any signed-in user: the templates they may run, so business pages can offer them.
pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(available_templates))
}

/// Keys that would shadow a fixed route.
const RESERVED_KEYS: &[&str] = &["tables", "available"];

/// Tables a template may never read or write.
const HIDDEN_TABLES: &[&str] = &["seaql_migrations", "sys_api_tokens", "sys_jwt_blacklist", "sys_seed_history"];

/// Columns holding secrets: never exported or imported.
fn is_secret(column: &str) -> bool {
    ["password", "secret", "token", "salt"].iter().any(|s| column.contains(s))
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct ColumnMap {
    pub column: String,
    /// The sheet's header for it.
    pub header: String,
    /// Read back on import.
    #[serde(default = "yes")]
    pub import: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Eq,
    Ne,
    Like,
    Gt,
    Gte,
    Lt,
    Lte,
}

impl Op {
    fn sql(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "<>",
            Self::Like => "LIKE",
            Self::Gt => ">",
            Self::Gte => ">=",
            Self::Lt => "<",
            Self::Lte => "<=",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Condition {
    pub column: String,
    pub op: Op,
    /// The query parameter that supplies the value; the condition is skipped without it.
    pub param: String,
}

#[derive(Serialize, ToSchema)]
pub struct TemplateVo {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub table_name: String,
    pub columns: Vec<ColumnMap>,
    pub conditions: Vec<Condition>,
    pub order_by: Option<String>,
    pub import_enabled: bool,
    /// Roles that may use it; empty for every role granted the export APIs.
    pub role_ids: Vec<i64>,
    pub updated_at: DateTime<FixedOffset>,
}

impl TryFrom<export_template::Model> for TemplateVo {
    type Error = AppError;

    fn try_from(t: export_template::Model) -> Result<Self, AppError> {
        Ok(Self {
            columns: serde_json::from_str(&t.columns).map_err(AppError::internal)?,
            conditions: serde_json::from_str(&t.conditions).map_err(AppError::internal)?,
            role_ids: serde_json::from_str(&t.role_ids).unwrap_or_default(),
            id: t.id,
            key: t.key,
            name: t.name,
            table_name: t.table_name,
            order_by: t.order_by,
            import_enabled: t.import_enabled,
            updated_at: t.updated_at,
        })
    }
}

/// List export templates
#[utoipa::path(get, path = "/export-templates", tag = "export-templates", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<TemplateVo>)))]
async fn list_templates(State(state): State<AppState>, Query(q): Query<PageQuery>) -> ApiResult<PageData<TemplateVo>> {
    let (page, page_size) = q.bounds();
    let mut query = export_template::Entity::find().order_by_desc(export_template::Column::Id);
    if let Some(k) = q.keyword() {
        query = query.filter(
            sea_orm::Condition::any()
                .add(export_template::Column::Name.like(k.clone()))
                .add(export_template::Column::Key.like(k.clone()))
                .add(export_template::Column::TableName.like(k.clone())),
        );
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let list = paginator.fetch_page(page - 1).await?.into_iter().map(TemplateVo::try_from).collect::<Result<_, _>>()?;
    ok(PageData { list, total, page, page_size })
}

/// Tables that templates may use.
#[utoipa::path(get, path = "/export-templates/tables", tag = "export-templates", security(("bearer" = [])),
    responses((status = 200, body = Vec<String>)))]
async fn list_tables(State(state): State<AppState>) -> ApiResult<Vec<String>> {
    let tables = introspect::tables(&state.db).await?;
    ok(tables.into_iter().filter(|t| !HIDDEN_TABLES.contains(&t.as_str())).collect())
}

#[derive(Serialize, ToSchema)]
pub struct ColumnInfo {
    pub name: String,
    /// The database's type name.
    pub ty: String,
    pub nullable: bool,
}

/// A table's columns (secrets left out)
#[utoipa::path(get, path = "/export-templates/tables/{table}", tag = "export-templates", security(("bearer" = [])),
    responses((status = 200, body = Vec<ColumnInfo>)))]
async fn table_columns(State(state): State<AppState>, Path(table): Path<String>) -> ApiResult<Vec<ColumnInfo>> {
    let cols = usable_columns(&state, &table).await?;
    ok(cols.into_iter().map(|c| ColumnInfo { name: c.name, ty: c.ty, nullable: c.nullable }).collect())
}

/// `table`'s columns minus secrets; an error when the table can't be used.
async fn usable_columns(state: &AppState, table: &str) -> Result<Vec<Col>, AppError> {
    if HIDDEN_TABLES.contains(&table) || !introspect::tables(&state.db).await?.iter().any(|t| t == table) {
        return Err(AppError::bad_request(format!("no usable table {table}")));
    }
    let cols = introspect::columns(&state.db, table).await?;
    Ok(cols.into_iter().filter(|c| is_ident(&c.name) && !is_secret(&c.name)).collect())
}

#[derive(Deserialize, ToSchema)]
pub struct TemplateReq {
    pub key: String,
    pub name: String,
    pub table_name: String,
    pub columns: Vec<ColumnMap>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    pub order_by: Option<String>,
    #[serde(default)]
    pub import_enabled: bool,
    #[serde(default)]
    pub role_ids: Vec<i64>,
}

/// Checks a template against the live schema.
async fn validate(state: &AppState, req: &TemplateReq) -> Result<(), AppError> {
    let key_ok = !req.key.is_empty()
        && req.key.len() <= 64
        && req.key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    // `/export-templates/tables/…` is taken.
    if !key_ok || RESERVED_KEYS.contains(&req.key.as_str()) {
        return Err(AppError::bad_request("key must be 1–64 letters, digits, - or _"));
    }
    if req.name.trim().is_empty() {
        return Err(AppError::bad_request("name is required"));
    }
    let cols = usable_columns(state, &req.table_name).await?;
    let known = |c: &str| cols.iter().any(|col| col.name == c);
    if req.columns.is_empty() || req.columns.len() > 100 {
        return Err(AppError::bad_request("pick 1–100 columns"));
    }
    let mut headers = std::collections::HashSet::new();
    for c in &req.columns {
        if !known(&c.column) {
            return Err(AppError::bad_request(format!("{} has no usable column {}", req.table_name, c.column)));
        }
        if c.header.trim().is_empty() || !headers.insert(c.header.trim().to_lowercase()) {
            return Err(AppError::bad_request(format!("header for {} is empty or repeated", c.column)));
        }
    }
    for c in &req.conditions {
        if !known(&c.column) {
            return Err(AppError::bad_request(format!("{} has no usable column {}", req.table_name, c.column)));
        }
        if !is_ident(&c.param) {
            return Err(AppError::bad_request(format!("parameter {} must be snake_case", c.param)));
        }
    }
    if let Some(order) = &req.order_by
        && !known(order.trim_start_matches('-'))
    {
        return Err(AppError::bad_request(format!("can't sort by {order}")));
    }
    Ok(())
}

fn roles(mut ids: Vec<i64>) -> Vec<i64> {
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Whether `user` may run `template`: admins always; others when it names none of the roles or
/// one of theirs.
fn may_use(template: &TemplateVo, user: &CurrentUser) -> bool {
    user.is_admin || template.role_ids.is_empty() || template.role_ids.iter().any(|r| user.role_ids.contains(r))
}

#[derive(Deserialize, IntoParams)]
pub struct AvailableQuery {
    /// Only templates on this table.
    pub table: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct AvailableVo {
    pub key: String,
    pub name: String,
    pub table_name: String,
    /// Query parameters its conditions read.
    pub params: Vec<String>,
    /// The caller may also import through it.
    pub can_import: bool,
}

/// Templates the caller may export with (and import with, where `can_import`)
#[utoipa::path(get, path = "/export-templates/available", tag = "export-templates", params(AvailableQuery),
    security(("bearer" = [])), responses((status = 200, body = Vec<AvailableVo>)))]
async fn available_templates(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<AvailableQuery>,
) -> ApiResult<Vec<AvailableVo>> {
    let perms = state.cache.perm_index(&state.db).await?;
    let granted = |method: &str, path: &str| current.is_admin || perms.allows(&current.role_ids, method, path);
    if !granted("GET", "/api/export-templates/{key}/export") {
        return ok(Vec::new());
    }
    let can_import = granted("POST", "/api/export-templates/{key}/import");
    let mut query = export_template::Entity::find().order_by_asc(export_template::Column::Name);
    if let Some(table) = q.table.filter(|t| !t.is_empty()) {
        query = query.filter(export_template::Column::TableName.eq(table));
    }
    let mut out = Vec::new();
    for t in query.all(&state.db).await? {
        let t = TemplateVo::try_from(t)?;
        if !may_use(&t, &current) {
            continue;
        }
        out.push(AvailableVo {
            params: t.conditions.iter().map(|c| c.param.clone()).collect(),
            can_import: can_import && t.import_enabled,
            key: t.key,
            name: t.name,
            table_name: t.table_name,
        });
    }
    ok(out)
}

fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).expect("serializes")
}

/// Create an export template
#[utoipa::path(post, path = "/export-templates", tag = "export-templates", request_body = TemplateReq, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn create_template(State(state): State<AppState>, Json(req): Json<TemplateReq>) -> ApiResult<i64> {
    validate(&state, &req).await?;
    if export_template::Entity::find().filter(export_template::Column::Key.eq(&req.key)).one(&state.db).await?.is_some()
    {
        return Err(AppError::Conflict(format!("a template with key {} exists", req.key)));
    }
    let now = Utc::now();
    let saved = export_template::ActiveModel {
        key: Set(req.key),
        name: Set(req.name.trim().to_owned()),
        table_name: Set(req.table_name),
        columns: Set(json(&req.columns)),
        conditions: Set(json(&req.conditions)),
        order_by: Set(req.order_by.filter(|o| !o.is_empty())),
        import_enabled: Set(req.import_enabled),
        role_ids: Set(json(&roles(req.role_ids))),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(saved.id)
}

/// Update an export template
#[utoipa::path(put, path = "/export-templates/{id}", tag = "export-templates", request_body = TemplateReq, security(("bearer" = [])))]
async fn update_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<TemplateReq>,
) -> ApiResult<()> {
    validate(&state, &req).await?;
    let existing =
        export_template::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("template"))?;
    let clash = export_template::Entity::find()
        .filter(export_template::Column::Key.eq(&req.key))
        .filter(export_template::Column::Id.ne(id))
        .one(&state.db)
        .await?;
    if clash.is_some() {
        return Err(AppError::Conflict(format!("a template with key {} exists", req.key)));
    }
    let mut am = existing.into_active_model();
    am.key = Set(req.key);
    am.name = Set(req.name.trim().to_owned());
    am.table_name = Set(req.table_name);
    am.columns = Set(json(&req.columns));
    am.conditions = Set(json(&req.conditions));
    am.order_by = Set(req.order_by.filter(|o| !o.is_empty()));
    am.import_enabled = Set(req.import_enabled);
    am.role_ids = Set(json(&roles(req.role_ids)));
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete export templates
#[utoipa::path(delete, path = "/export-templates", tag = "export-templates", request_body = IdsBody, security(("bearer" = [])))]
async fn delete_templates(State(state): State<AppState>, Json(body): Json<IdsBody>) -> ApiResult<()> {
    export_template::Entity::delete_many().filter(export_template::Column::Id.is_in(body.ids)).exec(&state.db).await?;
    ok_empty()
}

/// A template, re-checked against today's schema, with each mapped column's description.
struct Loaded {
    template: TemplateVo,
    /// Parallel to `template.columns`.
    cols: Vec<Col>,
    all: Vec<Col>,
}

async fn load(state: &AppState, key: &str, user: &CurrentUser) -> Result<Loaded, AppError> {
    let t = export_template::Entity::find()
        .filter(export_template::Column::Key.eq(key))
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::not_found("template"))?;
    let template = TemplateVo::try_from(t)?;
    if !may_use(&template, user) {
        return Err(AppError::Forbidden(format!("template {key} is not open to your role")));
    }
    let all = usable_columns(state, &template.table_name).await?;
    let mut cols = Vec::new();
    for c in &template.columns {
        let i = all.iter().position(|col| col.name == c.column).ok_or_else(|| {
            AppError::bad_request(format!(
                "{} no longer has column {}; edit the template",
                template.table_name, c.column
            ))
        })?;
        cols.push(Col { name: all[i].name.clone(), ty: all[i].ty.clone(), nullable: all[i].nullable });
    }
    Ok(Loaded { template, cols, all })
}

fn quote(backend: DatabaseBackend, ident: &str) -> String {
    // Identifiers were checked against the schema and are plain snake_case.
    match backend {
        DatabaseBackend::MySql => format!("`{ident}`"),
        _ => format!("\"{ident}\""),
    }
}

fn placeholder(backend: DatabaseBackend, n: usize) -> String {
    match backend {
        DatabaseBackend::Postgres => format!("${n}"),
        _ => "?".into(),
    }
}

/// A column's value as a sheet cell, read by the column's type.
fn cell(row: &QueryResult, col: &Col) -> Cell {
    let name = col.name.as_str();
    let text = || -> Cell {
        row.try_get::<Option<String>>("", name)
            .ok()
            .or_else(|| row.try_get::<Option<serde_json::Value>>("", name).ok().map(|v| v.map(|v| v.to_string())))
            .flatten()
            .unwrap_or_default()
            .into()
    };
    match introspect::kind_of(&col.ty) {
        Kind::Bool => row
            .try_get::<Option<bool>>("", name)
            .map_or_else(|_| text(), |v| v.map_or("".into(), |b| b.to_string().into())),
        Kind::Int | Kind::BigInt => match row.try_get::<Option<i64>>("", name) {
            Ok(v) => v.map_or("".into(), Cell::from),
            Err(_) => row.try_get::<Option<i32>>("", name).map_or_else(|_| text(), |v| v.map_or("".into(), Cell::from)),
        },
        Kind::Float => {
            row.try_get::<Option<f64>>("", name).map_or_else(|_| text(), |v| v.map_or("".into(), Cell::from))
        }
        Kind::DateTime => {
            let fmt = |s: String| -> Cell { s.into() };
            if let Ok(v) = row.try_get::<Option<DateTime<FixedOffset>>>("", name) {
                return fmt(v.map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default());
            }
            if let Ok(v) = row.try_get::<Option<DateTime<Utc>>>("", name) {
                return fmt(v.map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default());
            }
            if let Ok(v) = row.try_get::<Option<NaiveDateTime>>("", name) {
                return fmt(v.map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default());
            }
            text()
        }
        Kind::Date => match row.try_get::<Option<NaiveDate>>("", name) {
            Ok(v) => v.map(|d| d.to_string()).unwrap_or_default().into(),
            Err(_) => text(),
        },
        Kind::String | Kind::Text => text(),
    }
}

/// A sheet value as the column's type; `None` for an empty cell.
fn value(raw: &str, col: &Col) -> Result<Value, String> {
    let raw = raw.trim();
    let kind = introspect::kind_of(&col.ty);
    if raw.is_empty() {
        return match kind {
            Kind::String | Kind::Text if !col.nullable => Ok(Value::String(Some(String::new()))),
            _ if !col.nullable => Err(format!("{} is required", col.name)),
            Kind::Bool => Ok(Value::Bool(None)),
            Kind::Int | Kind::BigInt => Ok(Value::BigInt(None)),
            Kind::Float => Ok(Value::Double(None)),
            _ => Ok(Value::String(None)),
        };
    }
    let bad = || format!("{} can't be {raw:?}", col.name);
    Ok(match kind {
        Kind::Bool => Value::Bool(Some(match raw.to_lowercase().as_str() {
            "1" | "true" | "yes" | "y" | "是" => true,
            "0" | "false" | "no" | "n" | "否" => false,
            _ => return Err(bad()),
        })),
        // Spreadsheets hand back whole numbers as `12.0`.
        Kind::Int | Kind::BigInt => {
            let n: f64 = raw.parse().map_err(|_| bad())?;
            if n.fract() != 0.0 {
                return Err(bad());
            }
            Value::BigInt(Some(n as i64))
        }
        Kind::Float => Value::Double(Some(raw.parse().map_err(|_| bad())?)),
        Kind::DateTime => {
            let at = DateTime::parse_from_rfc3339(raw)
                .ok()
                .or_else(|| {
                    NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S")
                        .or_else(|_| NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M"))
                        .ok()
                        .map(|n| n.and_utc().fixed_offset())
                })
                .ok_or_else(bad)?;
            Value::ChronoDateTimeWithTimeZone(Some(at))
        }
        Kind::Date => Value::ChronoDate(Some(NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| bad())?)),
        Kind::String | Kind::Text => Value::String(Some(raw.to_owned())),
    })
}

/// Export rows through a template (query parameters feed its conditions)
#[utoipa::path(get, path = "/export-templates/{key}/export", tag = "export-templates", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>)))]
async fn export_rows(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(key): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Xlsx, AppError> {
    let Loaded { template, cols, all } = load(&state, &key, &current).await?;
    let backend = state.db.get_database_backend();
    let select: Vec<String> = cols.iter().map(|c| quote(backend, &c.name)).collect();
    let mut sql = format!("SELECT {} FROM {}", select.join(", "), quote(backend, &template.table_name));
    let mut values: Vec<Value> = Vec::new();
    let mut wheres = Vec::new();
    for c in &template.conditions {
        let Some(raw) = params.get(&c.param).filter(|v| !v.is_empty()) else { continue };
        let col =
            all.iter().find(|x| x.name == c.column).ok_or_else(|| AppError::bad_request("template is out of date"))?;
        let v = if c.op == Op::Like {
            Value::String(Some(format!("%{raw}%")))
        } else {
            value(raw, col).map_err(AppError::bad_request)?
        };
        values.push(v);
        wheres.push(format!("{} {} {}", quote(backend, &c.column), c.op.sql(), placeholder(backend, values.len())));
    }
    if !wheres.is_empty() {
        sql += &format!(" WHERE {}", wheres.join(" AND "));
    }
    if let Some(order) = &template.order_by {
        let desc = order.starts_with('-');
        sql += &format!(
            " ORDER BY {} {}",
            quote(backend, order.trim_start_matches('-')),
            if desc { "DESC" } else { "ASC" }
        );
    }
    sql += &format!(" LIMIT {}", excel::MAX_EXPORT_ROWS);
    let rows = state.db.query_all_raw(Statement::from_sql_and_values(backend, sql, values)).await?;
    let headers: Vec<&str> = template.columns.iter().map(|c| c.header.as_str()).collect();
    let data = rows.iter().map(|r| cols.iter().map(|c| cell(r, c)).collect()).collect();
    let sheet: String = template.name.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    let bytes = excel::workbook(if sheet.is_empty() { "Sheet1" } else { &sheet }, &headers, data)?;
    Ok(Xlsx { filename: format!("{}-{}.xlsx", template.key, Utc::now().format("%Y%m%d%H%M%S")), bytes })
}

/// An empty sheet with the template's import headers
#[utoipa::path(get, path = "/export-templates/{key}/sample", tag = "export-templates", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>)))]
async fn sample_sheet(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(key): Path<String>,
) -> Result<Xlsx, AppError> {
    let Loaded { template, .. } = load(&state, &key, &current).await?;
    if !template.import_enabled {
        return Err(AppError::bad_request("this template doesn't allow imports"));
    }
    let headers: Vec<&str> = template.columns.iter().filter(|c| c.import).map(|c| c.header.as_str()).collect();
    let bytes = excel::workbook("Sheet1", &headers, Vec::new())?;
    Ok(Xlsx { filename: format!("{}-sample.xlsx", template.key), bytes })
}

#[derive(Serialize, ToSchema)]
pub struct ImportSummary {
    pub imported: usize,
}

/// Import rows through a template (multipart, field `file`); all or nothing
#[utoipa::path(post, path = "/export-templates/{key}/import", tag = "export-templates", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", content = String),
    responses((status = 200, body = ImportSummary)))]
async fn import_rows(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(key): Path<String>,
    mut form: Multipart,
) -> ApiResult<ImportSummary> {
    let Loaded { template, cols, all } = load(&state, &key, &current).await?;
    if !template.import_enabled {
        return Err(AppError::bad_request("this template doesn't allow imports"));
    }
    let mut bytes = None;
    while let Some(field) = form.next_field().await.map_err(|e| AppError::bad_request(e.body_text()))? {
        if field.name() == Some("file") {
            bytes = Some(field.bytes().await.map_err(|e| AppError::bad_request(e.body_text()))?);
        }
    }
    let rows = excel::read_rows(&bytes.ok_or_else(|| AppError::bad_request("no file in the request"))?)?;
    let mapped: Vec<(&ColumnMap, &Col)> = template.columns.iter().zip(&cols).filter(|(m, _)| m.import).collect();
    if let Some(first) = rows.first() {
        let missing: Vec<&str> = mapped
            .iter()
            .map(|(m, _)| m.header.as_str())
            .filter(|h| !first.contains_key(&h.trim().to_lowercase()))
            .collect();
        if missing.len() == mapped.len() {
            return Err(AppError::bad_request("no header matches the template; download the sample"));
        }
    }
    // Timestamps the sheet doesn't carry are filled in.
    let stamps: Vec<&Col> = all
        .iter()
        .filter(|c| (c.name == "created_at" || c.name == "updated_at") && !mapped.iter().any(|(_, m)| m.name == c.name))
        .collect();
    let backend = state.db.get_database_backend();
    let names: Vec<String> = mapped
        .iter()
        .map(|(_, c)| c.name.as_str())
        .chain(stamps.iter().map(|c| c.name.as_str()))
        .map(|n| quote(backend, n))
        .collect();
    let marks: Vec<String> = (1..=names.len()).map(|n| placeholder(backend, n)).collect();
    let sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        quote(backend, &template.table_name),
        names.join(", "),
        marks.join(", ")
    );
    let now: DateTime<FixedOffset> = Utc::now().into();
    let txn = state.db.begin().await?;
    for row in &rows {
        let line = row.get("#").cloned().unwrap_or_default();
        let mut values = Vec::with_capacity(names.len());
        for (m, col) in &mapped {
            let raw = row.get(&m.header.trim().to_lowercase()).map_or("", String::as_str);
            values.push(value(raw, col).map_err(|e| AppError::bad_request(format!("row {line}: {e}")))?);
        }
        values.extend(stamps.iter().map(|_| Value::ChronoDateTimeWithTimeZone(Some(now))));
        txn.execute_raw(Statement::from_sql_and_values(backend, &sql, values))
            .await
            .map_err(|e| AppError::bad_request(format!("row {line}: {}", short(&e.to_string()))))?;
    }
    txn.commit().await?;
    ok(ImportSummary { imported: rows.len() })
}

/// The useful end of a database error.
fn short(e: &str) -> String {
    e.rsplit(": ").next().unwrap_or(e).chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(ty: &str, nullable: bool) -> Col {
        Col { name: "c".into(), ty: ty.into(), nullable }
    }

    #[test]
    fn sheet_values_take_the_column_type() {
        assert_eq!(value("12.0", &col("bigint", false)).unwrap(), Value::BigInt(Some(12)));
        assert!(value("1.5", &col("integer", false)).is_err());
        assert_eq!(value("是", &col("boolean", false)).unwrap(), Value::Bool(Some(true)));
        assert_eq!(value("", &col("bigint", true)).unwrap(), Value::BigInt(None));
        assert!(value("", &col("bigint", false)).is_err(), "required");
        assert_eq!(value("", &col("varchar", false)).unwrap(), Value::String(Some(String::new())));
        assert!(matches!(
            value("2026-01-02 03:04:05", &col("timestamp with time zone", false)).unwrap(),
            Value::ChronoDateTimeWithTimeZone(Some(_))
        ));
        assert!(value("soon", &col("datetime", false)).is_err());
        assert!(is_secret("password_hash") && is_secret("token_hash") && !is_secret("username"));
    }
}
