//! Form designer: forms laid out in the admin, filled in by signed-in users at `/f/<key>`.
//!
//! A form's schema is a list of fields. Answers are checked against it on the server (required,
//! type, choices, bounds) and stored as JSON, one row per answer; they can be listed, deleted and
//! exported as a spreadsheet.

use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery};
use crate::{
    entity::{dict, dict_item, form, form_submission, user},
    error::{ApiResult, AppError, ok, ok_empty},
    excel::{self, Cell, Xlsx},
    middleware::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_forms, create_form, delete_forms))
        .routes(routes!(update_form))
        .routes(routes!(list_submissions, delete_submissions))
        .routes(routes!(export_submissions))
}

/// For any signed-in user: open a form and answer it.
pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(open_form, submit_form))
}

const MAX_FIELDS: usize = 100;
const MAX_TEXT: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Textarea,
    Number,
    Email,
    Phone,
    Select,
    Radio,
    Checkbox,
    Switch,
    Date,
    Datetime,
    /// Not an input: a heading or paragraph between fields.
    Section,
}

impl FieldKind {
    fn has_choices(self) -> bool {
        matches!(self, Self::Select | Self::Radio | Self::Checkbox)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Choice {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Field {
    pub kind: FieldKind,
    /// Key in the answer: snake_case. Ignored for sections.
    #[serde(default)]
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub placeholder: Option<String>,
    /// Shown under the input.
    #[serde(default)]
    pub help: Option<String>,
    /// Choices for select, radio and checkbox (unless `dict` supplies them).
    #[serde(default)]
    pub options: Vec<Choice>,
    /// Dictionary code whose items are the choices.
    #[serde(default)]
    pub dict: Option<String>,
    /// Bounds: the value for numbers, the length for text.
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// `half` puts two fields on a row.
    #[serde(default)]
    pub width: Option<String>,
    #[serde(default)]
    pub default: Option<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
pub struct Schema {
    pub fields: Vec<Field>,
}

fn snake(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl Schema {
    /// Why it can't be saved, if it can't.
    pub fn check(&self) -> Result<(), String> {
        if self.fields.iter().filter(|f| f.kind != FieldKind::Section).count() == 0 {
            return Err("add at least one field".into());
        }
        if self.fields.len() > MAX_FIELDS {
            return Err(format!("at most {MAX_FIELDS} fields"));
        }
        let mut names = HashSet::new();
        for f in &self.fields {
            if f.label.trim().is_empty() {
                return Err("every field needs a label".into());
            }
            if f.kind == FieldKind::Section {
                continue;
            }
            if !snake(&f.name) {
                return Err(format!("{}: the field name must be snake_case", f.label));
            }
            if !names.insert(f.name.as_str()) {
                return Err(format!("field name {} is used twice", f.name));
            }
            let dict = f.dict.as_deref().filter(|d| !d.is_empty());
            if f.kind.has_choices() && dict.is_none() && f.options.is_empty() {
                return Err(format!("{}: add choices or pick a dictionary", f.label));
            }
            if let (Some(min), Some(max)) = (f.min, f.max)
                && min > max
            {
                return Err(format!("{}: the minimum is above the maximum", f.label));
            }
        }
        Ok(())
    }
}

/// Loads the dictionaries a schema names: code → allowed values.
async fn dict_values(state: &AppState, schema: &Schema) -> Result<HashMap<String, HashSet<String>>, AppError> {
    let codes: Vec<String> = schema
        .fields
        .iter()
        .filter_map(|f| f.dict.clone())
        .filter(|d| !d.is_empty())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let mut out = HashMap::new();
    if codes.is_empty() {
        return Ok(out);
    }
    let dicts = dict::Entity::find().filter(dict::Column::Code.is_in(codes)).all(&state.db).await?;
    for d in dicts {
        let items = dict_item::Entity::find()
            .filter(dict_item::Column::DictId.eq(d.id))
            .filter(dict_item::Column::Enabled.eq(true))
            .all(&state.db)
            .await?;
        out.insert(d.code, items.into_iter().map(|i| i.value).collect());
    }
    Ok(out)
}

/// Checks an answer against the schema; returns it with only the form's fields, typed.
pub fn validate(
    schema: &Schema,
    dicts: &HashMap<String, HashSet<String>>,
    input: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for f in schema.fields.iter().filter(|f| f.kind != FieldKind::Section) {
        let raw = input.get(&f.name).filter(|v| match v {
            Value::Null => false,
            Value::String(s) => !s.trim().is_empty(),
            Value::Array(a) => !a.is_empty(),
            _ => true,
        });
        let Some(raw) = raw else {
            if f.required && f.kind != FieldKind::Switch {
                return Err(format!("{} is required", f.label));
            }
            if f.kind == FieldKind::Switch {
                out.insert(f.name.clone(), Value::Bool(false));
            }
            continue;
        };
        let bad = || format!("{}: invalid value", f.label);
        let choices: Option<HashSet<String>> = match f.dict.as_deref().filter(|d| !d.is_empty()) {
            Some(code) => Some(dicts.get(code).cloned().unwrap_or_default()),
            None if f.kind.has_choices() => Some(f.options.iter().map(|o| o.value.clone()).collect()),
            None => None,
        };
        let text = |v: &Value| -> Result<String, String> {
            let s = match v {
                Value::String(s) => s.trim().to_owned(),
                Value::Number(n) => n.to_string(),
                _ => return Err(bad()),
            };
            let len = s.chars().count() as f64;
            if len > MAX_TEXT as f64 || f.min.is_some_and(|m| len < m) || f.max.is_some_and(|m| len > m) {
                return Err(format!("{}: length out of range", f.label));
            }
            Ok(s)
        };
        let value = match f.kind {
            FieldKind::Text | FieldKind::Textarea => Value::String(text(raw)?),
            FieldKind::Email => {
                let s = text(raw)?;
                let ok = s.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !s.contains(' '));
                if !ok {
                    return Err(format!("{}: not an email address", f.label));
                }
                Value::String(s)
            }
            FieldKind::Phone => {
                let s = text(raw)?;
                if !s.chars().all(|c| c.is_ascii_digit() || "+-() ".contains(c)) || s.len() < 5 {
                    return Err(format!("{}: not a phone number", f.label));
                }
                Value::String(s)
            }
            FieldKind::Number => {
                let n = match raw {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                }
                .filter(|n| n.is_finite())
                .ok_or_else(bad)?;
                if f.min.is_some_and(|m| n < m) || f.max.is_some_and(|m| n > m) {
                    return Err(format!("{}: out of range", f.label));
                }
                serde_json::Number::from_f64(n).map(Value::Number).ok_or_else(bad)?
            }
            FieldKind::Select | FieldKind::Radio => {
                let s = text(raw)?;
                if !choices.as_ref().is_some_and(|c| c.contains(&s)) {
                    return Err(format!("{}: not one of the choices", f.label));
                }
                Value::String(s)
            }
            FieldKind::Checkbox => {
                let Value::Array(items) = raw else { return Err(bad()) };
                let mut picked = Vec::new();
                for item in items {
                    let s = text(item)?;
                    if !choices.as_ref().is_some_and(|c| c.contains(&s)) {
                        return Err(format!("{}: not one of the choices", f.label));
                    }
                    if !picked.contains(&Value::String(s.clone())) {
                        picked.push(Value::String(s));
                    }
                }
                let n = picked.len() as f64;
                if f.min.is_some_and(|m| n < m) || f.max.is_some_and(|m| n > m) {
                    return Err(format!(
                        "{}: pick between {} and {}",
                        f.label,
                        f.min.unwrap_or(0.0),
                        f.max.unwrap_or(n)
                    ));
                }
                Value::Array(picked)
            }
            FieldKind::Switch => Value::Bool(match raw {
                Value::Bool(b) => *b,
                Value::String(s) => matches!(s.as_str(), "true" | "1"),
                _ => return Err(bad()),
            }),
            FieldKind::Date => {
                let s = text(raw)?;
                NaiveDate::parse_from_str(&s, "%Y-%m-%d").map_err(|_| bad())?;
                Value::String(s)
            }
            FieldKind::Datetime => {
                let s = text(raw)?;
                let ok = DateTime::parse_from_rfc3339(&s).is_ok()
                    || NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M").is_ok()
                    || NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S").is_ok();
                if !ok {
                    return Err(bad());
                }
                Value::String(s)
            }
            FieldKind::Section => continue,
        };
        out.insert(f.name.clone(), value);
    }
    Ok(out)
}

#[derive(Serialize, ToSchema)]
pub struct FormVo {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub schema: Schema,
    pub enabled: bool,
    pub submissions: u64,
    pub updated_at: DateTime<FixedOffset>,
}

fn schema_of(f: &form::Model) -> Schema {
    serde_json::from_str(&f.schema).unwrap_or_default()
}

/// List forms
#[utoipa::path(get, path = "/forms", tag = "forms", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<FormVo>)))]
async fn list_forms(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<PageQuery>,
) -> ApiResult<PageData<FormVo>> {
    let (page, page_size) = q.bounds();
    let mut query = form::Entity::find().order_by_desc(form::Column::Id);
    if let Some(t) = crate::tenant::scope(&current) {
        query = query.filter(form::Column::TenantId.eq(t));
    }
    if let Some(k) = q.keyword() {
        query =
            query.filter(sea_orm::Condition::any().add(form::Column::Name.like(&k)).add(form::Column::Key.like(&k)));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let forms = paginator.fetch_page(page - 1).await?;
    let counts: Vec<(i64, i64)> = form_submission::Entity::find()
        .select_only()
        .column(form_submission::Column::FormId)
        .column_as(form_submission::Column::Id.count(), "n")
        .filter(form_submission::Column::FormId.is_in(forms.iter().map(|f| f.id)))
        .group_by(form_submission::Column::FormId)
        .into_tuple()
        .all(&state.db)
        .await?;
    let list = forms
        .into_iter()
        .map(|f| FormVo {
            schema: schema_of(&f),
            submissions: counts.iter().find(|(id, _)| *id == f.id).map_or(0, |(_, n)| *n as u64),
            id: f.id,
            key: f.key,
            name: f.name,
            description: f.description,
            enabled: f.enabled,
            updated_at: f.updated_at,
        })
        .collect();
    ok(PageData { list, total, page, page_size })
}

#[derive(Deserialize, ToSchema)]
pub struct FormReq {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub schema: Schema,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

fn check_req(req: &FormReq) -> Result<(), AppError> {
    let key_ok = !req.key.is_empty()
        && req.key.len() <= 64
        && req.key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !key_ok {
        return Err(AppError::bad_request("key must be 1–64 letters, digits, - or _"));
    }
    if req.name.trim().is_empty() {
        return Err(AppError::bad_request("name is required"));
    }
    req.schema.check().map_err(AppError::bad_request)
}

async fn key_taken(state: &AppState, key: &str, except: Option<i64>) -> Result<bool, AppError> {
    let mut q = form::Entity::find().filter(form::Column::Key.eq(key));
    if let Some(id) = except {
        q = q.filter(form::Column::Id.ne(id));
    }
    Ok(q.one(&state.db).await?.is_some())
}

/// Create a form
#[utoipa::path(post, path = "/forms", tag = "forms", request_body = FormReq, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn create_form(State(state): State<AppState>, current: CurrentUser, Json(req): Json<FormReq>) -> ApiResult<i64> {
    check_req(&req)?;
    if key_taken(&state, &req.key, None).await? {
        return Err(AppError::Conflict(format!("a form with key {} exists", req.key)));
    }
    let now = Utc::now();
    let saved = form::ActiveModel {
        tenant_id: Set(crate::tenant::for_new(&current, None)),
        key: Set(req.key),
        name: Set(req.name.trim().to_owned()),
        description: Set(req.description.filter(|d| !d.trim().is_empty())),
        schema: Set(serde_json::to_string(&req.schema).expect("serializes")),
        enabled: Set(req.enabled),
        created_by: Set(current.id),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(saved.id)
}

/// Update a form (answers already given are kept as they were)
#[utoipa::path(put, path = "/forms/{id}", tag = "forms", request_body = FormReq, security(("bearer" = [])))]
async fn update_form(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<FormReq>,
) -> ApiResult<()> {
    check_req(&req)?;
    let found = managed(&state, &current, id).await?;
    if key_taken(&state, &req.key, Some(id)).await? {
        return Err(AppError::Conflict(format!("a form with key {} exists", req.key)));
    }
    let mut am = found.into_active_model();
    am.key = Set(req.key);
    am.name = Set(req.name.trim().to_owned());
    am.description = Set(req.description.filter(|d| !d.trim().is_empty()));
    am.schema = Set(serde_json::to_string(&req.schema).expect("serializes"));
    am.enabled = Set(req.enabled);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete forms and their answers
#[utoipa::path(delete, path = "/forms", tag = "forms", request_body = IdsBody, security(("bearer" = [])))]
async fn delete_forms(State(state): State<AppState>, current: CurrentUser, Json(body): Json<IdsBody>) -> ApiResult<()> {
    let mut ids = body.ids;
    if let Some(t) = crate::tenant::scope(&current) {
        ids = form::Entity::find()
            .filter(form::Column::Id.is_in(ids))
            .filter(form::Column::TenantId.eq(t))
            .select_only()
            .column(form::Column::Id)
            .into_tuple()
            .all(&state.db)
            .await?;
    }
    let body = IdsBody { ids };
    let txn = state.db.begin().await?;
    form_submission::Entity::delete_many()
        .filter(form_submission::Column::FormId.is_in(body.ids.clone()))
        .exec(&txn)
        .await?;
    form::Entity::delete_many().filter(form::Column::Id.is_in(body.ids)).exec(&txn).await?;
    txn.commit().await?;
    ok_empty()
}

#[derive(Serialize, ToSchema)]
pub struct SubmissionVo {
    pub id: i64,
    pub data: Value,
    pub user_id: i64,
    pub username: String,
    pub created_at: DateTime<FixedOffset>,
}

/// A form the caller manages: their tenant's (any, for the platform).
async fn managed(state: &AppState, current: &CurrentUser, id: i64) -> Result<form::Model, AppError> {
    let f = form::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("form"))?;
    crate::tenant::ensure_own(current, f.tenant_id, "form")?;
    Ok(f)
}

async fn usernames(state: &AppState, ids: impl Iterator<Item = i64>) -> Result<HashMap<i64, String>, AppError> {
    let ids: HashSet<i64> = ids.collect();
    Ok(user::Entity::find()
        .filter(user::Column::Id.is_in(ids))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|u| (u.id, u.username))
        .collect())
}

/// A form's answers, newest first
#[utoipa::path(get, path = "/forms/{id}/submissions", tag = "forms", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<SubmissionVo>)))]
async fn list_submissions(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Query(q): Query<PageQuery>,
) -> ApiResult<PageData<SubmissionVo>> {
    managed(&state, &current, id).await?;
    let (page, page_size) = q.bounds();
    let mut query = form_submission::Entity::find()
        .filter(form_submission::Column::FormId.eq(id))
        .order_by_desc(form_submission::Column::Id);
    if let Some(k) = q.keyword() {
        query = query.filter(form_submission::Column::Data.like(k));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let rows = paginator.fetch_page(page - 1).await?;
    let names = usernames(&state, rows.iter().map(|r| r.user_id)).await?;
    let list = rows
        .into_iter()
        .map(|r| SubmissionVo {
            data: serde_json::from_str(&r.data).unwrap_or(Value::Null),
            username: names.get(&r.user_id).cloned().unwrap_or_default(),
            id: r.id,
            user_id: r.user_id,
            created_at: r.created_at,
        })
        .collect();
    ok(PageData { list, total, page, page_size })
}

/// Delete answers
#[utoipa::path(delete, path = "/forms/{id}/submissions", tag = "forms", request_body = IdsBody, security(("bearer" = [])))]
async fn delete_submissions(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<IdsBody>,
) -> ApiResult<()> {
    managed(&state, &current, id).await?;
    form_submission::Entity::delete_many()
        .filter(form_submission::Column::FormId.eq(id))
        .filter(form_submission::Column::Id.is_in(body.ids))
        .exec(&state.db)
        .await?;
    ok_empty()
}

/// Display text of an answer: choice labels instead of values.
fn display(f: &Field, v: &Value, dict_labels: &HashMap<(String, String), String>) -> String {
    let label = |s: &str| -> String {
        if let Some(code) = f.dict.as_deref().filter(|d| !d.is_empty()) {
            return dict_labels.get(&(code.to_owned(), s.to_owned())).cloned().unwrap_or_else(|| s.to_owned());
        }
        f.options.iter().find(|o| o.value == s).map_or_else(|| s.to_owned(), |o| o.label.clone())
    };
    match v {
        Value::String(s) => label(s),
        Value::Array(items) => items.iter().filter_map(Value::as_str).map(label).collect::<Vec<_>>().join(", "),
        Value::Bool(b) => if *b { "✓" } else { "" }.into(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Export a form's answers as a spreadsheet
#[utoipa::path(get, path = "/forms/{id}/submissions/export", tag = "forms", security(("bearer" = [])),
    responses((status = 200, content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", body = Vec<u8>)))]
async fn export_submissions(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Xlsx, AppError> {
    let f = managed(&state, &current, id).await?;
    let schema = schema_of(&f);
    let fields: Vec<&Field> = schema.fields.iter().filter(|x| x.kind != FieldKind::Section).collect();
    let rows = form_submission::Entity::find()
        .filter(form_submission::Column::FormId.eq(id))
        .order_by_desc(form_submission::Column::Id)
        .limit(excel::MAX_EXPORT_ROWS)
        .all(&state.db)
        .await?;
    let names = usernames(&state, rows.iter().map(|r| r.user_id)).await?;
    let mut dict_labels = HashMap::new();
    let codes: HashSet<&str> = fields.iter().filter_map(|x| x.dict.as_deref()).collect();
    if !codes.is_empty() {
        for d in dict::Entity::find().filter(dict::Column::Code.is_in(codes)).all(&state.db).await? {
            for i in dict_item::Entity::find().filter(dict_item::Column::DictId.eq(d.id)).all(&state.db).await? {
                dict_labels.insert((d.code.clone(), i.value), i.label);
            }
        }
    }
    let mut headers: Vec<&str> = vec!["#", "User", "Submitted"];
    headers.extend(fields.iter().map(|x| x.label.as_str()));
    let data = rows
        .iter()
        .map(|r| {
            let answer: Map<String, Value> = serde_json::from_str(&r.data).unwrap_or_default();
            let mut row: Vec<Cell> = vec![
                r.id.into(),
                names.get(&r.user_id).cloned().unwrap_or_default().into(),
                r.created_at.format("%Y-%m-%d %H:%M:%S").to_string().into(),
            ];
            row.extend(
                fields.iter().map(|x| display(x, answer.get(&x.name).unwrap_or(&Value::Null), &dict_labels).into()),
            );
            row
        })
        .collect();
    let sheet: String = f.name.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    let bytes = excel::workbook(if sheet.is_empty() { "Sheet1" } else { &sheet }, &headers, data)?;
    Ok(Xlsx { filename: format!("{}-{}.xlsx", f.key, Utc::now().format("%Y%m%d%H%M%S")), bytes })
}

#[derive(Serialize, ToSchema)]
pub struct OpenForm {
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub schema: Schema,
    /// Choices of the dictionaries the form uses: code → items.
    pub dicts: HashMap<String, Vec<Choice>>,
}

/// An open form the caller may fill in: the platform's (open to all) or their tenant's.
async fn open(state: &AppState, current: &CurrentUser, key: &str) -> Result<form::Model, AppError> {
    let f = form::Entity::find().filter(form::Column::Key.eq(key)).one(&state.db).await?;
    f.filter(|f| f.enabled && (f.tenant_id == crate::tenant::PLATFORM || f.tenant_id == current.tenant_id))
        .ok_or_else(|| AppError::not_found("form"))
}

/// Open a form to fill in
#[utoipa::path(get, path = "/forms/fill/{key}", tag = "forms", security(("bearer" = [])),
    responses((status = 200, body = OpenForm)))]
async fn open_form(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(key): Path<String>,
) -> ApiResult<OpenForm> {
    let f = open(&state, &current, &key).await?;
    let schema = schema_of(&f);
    let mut dicts = HashMap::new();
    let codes: HashSet<&str> =
        schema.fields.iter().filter_map(|x| x.dict.as_deref()).filter(|d| !d.is_empty()).collect();
    if !codes.is_empty() {
        for d in dict::Entity::find().filter(dict::Column::Code.is_in(codes)).all(&state.db).await? {
            let items = dict_item::Entity::find()
                .filter(dict_item::Column::DictId.eq(d.id))
                .filter(dict_item::Column::Enabled.eq(true))
                .order_by_asc(dict_item::Column::Sort)
                .all(&state.db)
                .await?;
            dicts.insert(d.code, items.into_iter().map(|i| Choice { label: i.label, value: i.value }).collect());
        }
    }
    ok(OpenForm { key: f.key, name: f.name, description: f.description, schema, dicts })
}

/// Submit an answer to a form
#[utoipa::path(post, path = "/forms/fill/{key}", tag = "forms", request_body = Object, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn submit_form(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(key): Path<String>,
    Json(body): Json<Map<String, Value>>,
) -> ApiResult<i64> {
    let f = open(&state, &current, &key).await?;
    let schema = schema_of(&f);
    let dicts = dict_values(&state, &schema).await?;
    let answer = validate(&schema, &dicts, &body).map_err(AppError::bad_request)?;
    let saved = form_submission::ActiveModel {
        form_id: Set(f.id),
        data: Set(Value::Object(answer).to_string()),
        user_id: Set(current.id),
        created_at: Set(Utc::now().into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(saved.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn answers_are_checked_against_the_schema() {
        let schema: Schema = serde_json::from_value(json!({"fields": [
            {"kind": "section", "label": "About you"},
            {"kind": "text", "name": "name", "label": "Name", "required": true, "max": 10},
            {"kind": "number", "name": "age", "label": "Age", "min": 0, "max": 150},
            {"kind": "radio", "name": "size", "label": "Size", "options": [{"label": "S", "value": "s"}, {"label": "M", "value": "m"}]},
            {"kind": "checkbox", "name": "tags", "label": "Tags", "options": [{"label": "A", "value": "a"}, {"label": "B", "value": "b"}], "max": 1},
            {"kind": "switch", "name": "agree", "label": "Agree"},
            {"kind": "date", "name": "day", "label": "Day"},
            {"kind": "email", "name": "mail", "label": "Mail"},
        ]}))
        .unwrap();
        assert!(schema.check().is_ok());
        let none = HashMap::new();
        let run = |v: Value| validate(&schema, &none, v.as_object().unwrap());
        let good =
            run(json!({"name": " Ann ", "age": "42", "size": "m", "tags": ["a"], "day": "2026-12-21", "extra": 1}))
                .unwrap();
        assert_eq!(
            Value::Object(good),
            json!({"name": "Ann", "age": 42.0, "size": "m", "tags": ["a"], "agree": false, "day": "2026-12-21"})
        );
        for bad in [
            json!({}),
            json!({"name": "far too long a name"}),
            json!({"name": "a", "age": 200}),
            json!({"name": "a", "size": "xl"}),
            json!({"name": "a", "tags": ["a", "b"]}),
            json!({"name": "a", "day": "21/12/2026"}),
            json!({"name": "a", "mail": "nope"}),
        ] {
            assert!(run(bad.clone()).is_err(), "{bad}");
        }
        let dup: Schema = serde_json::from_value(json!({"fields": [
            {"kind": "text", "name": "a", "label": "A"}, {"kind": "text", "name": "a", "label": "B"}]}))
        .unwrap();
        assert!(dup.check().is_err());
    }
}
