//! Form domain logic. HTTP stays in [`super::api`].

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    Set, TransactionTrait,
};
use serde_json::{Map, Value};

use super::dto::{Choice, Field, FieldKind, FormReq, FormVo, OpenForm, Schema, SubmissionVo};
use crate::{
    api::{IdsBody, PageData, PageQuery},
    entity::{dict, dict_item, form, form_submission, user},
    error::AppError,
    excel::{self, Cell, Xlsx},
    middleware::CurrentUser,
    scope::tenant,
    state::AppState,
};

const MAX_TEXT: usize = 5000;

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
                let ok = DateTime::<FixedOffset>::parse_from_rfc3339(&s).is_ok()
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

fn schema_of(f: &form::Model) -> Schema {
    serde_json::from_str(&f.schema).unwrap_or_default()
}

async fn key_taken(state: &AppState, key: &str, except: Option<i64>) -> Result<bool, AppError> {
    let mut q = form::Entity::find().filter(form::Column::Key.eq(key));
    if let Some(id) = except {
        q = q.filter(form::Column::Id.ne(id));
    }
    Ok(q.one(&state.db).await?.is_some())
}

/// A form the caller manages: their tenant's (any, for the platform).
pub async fn managed(state: &AppState, current: &CurrentUser, id: i64) -> Result<form::Model, AppError> {
    let f = form::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("form"))?;
    tenant::ensure_own(current, f.tenant_id, "form")?;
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

/// An open form the caller may fill in: the platform's (open to all) or their tenant's.
async fn open(state: &AppState, current: &CurrentUser, key: &str) -> Result<form::Model, AppError> {
    let f = form::Entity::find().filter(form::Column::Key.eq(key)).one(&state.db).await?;
    f.filter(|f| f.enabled && (f.tenant_id == tenant::PLATFORM || f.tenant_id == current.tenant_id))
        .ok_or_else(|| AppError::not_found("form"))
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

pub async fn list(state: &AppState, current: &CurrentUser, q: &PageQuery) -> Result<PageData<FormVo>, AppError> {
    let (page, page_size) = q.bounds();
    let mut query = form::Entity::find().order_by_desc(form::Column::Id);
    if let Some(t) = tenant::scope(current) {
        query = query.filter(form::Column::TenantId.eq(t));
    }
    if let Some(k) = q.keyword() {
        query = query.filter(
            sea_orm::Condition::any().add(form::Column::Name.like(k.clone())).add(form::Column::Key.like(k.clone())),
        );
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
    Ok(PageData { list, total, page, page_size })
}

pub async fn create(state: &AppState, current: &CurrentUser, req: FormReq) -> Result<i64, AppError> {
    req.validate()?;
    if key_taken(state, &req.key, None).await? {
        return Err(AppError::Conflict(format!("a form with key {} exists", req.key)));
    }
    let now = Utc::now();
    let saved = form::ActiveModel {
        tenant_id: Set(tenant::for_new(current, None)),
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
    Ok(saved.id)
}

pub async fn update(state: &AppState, current: &CurrentUser, id: i64, req: FormReq) -> Result<(), AppError> {
    req.validate()?;
    let found = managed(state, current, id).await?;
    if key_taken(state, &req.key, Some(id)).await? {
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
    Ok(())
}

pub async fn delete_many(state: &AppState, current: &CurrentUser, body: IdsBody) -> Result<(), AppError> {
    let mut ids = body.ids;
    if let Some(t) = tenant::scope(current) {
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
    Ok(())
}

pub async fn list_submissions(
    state: &AppState,
    current: &CurrentUser,
    id: i64,
    q: &PageQuery,
) -> Result<PageData<SubmissionVo>, AppError> {
    managed(state, current, id).await?;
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
    let names = usernames(state, rows.iter().map(|r| r.user_id)).await?;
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
    Ok(PageData { list, total, page, page_size })
}

pub async fn delete_submissions(
    state: &AppState,
    current: &CurrentUser,
    id: i64,
    body: IdsBody,
) -> Result<(), AppError> {
    managed(state, current, id).await?;
    form_submission::Entity::delete_many()
        .filter(form_submission::Column::FormId.eq(id))
        .filter(form_submission::Column::Id.is_in(body.ids))
        .exec(&state.db)
        .await?;
    Ok(())
}

pub async fn export_submissions(state: &AppState, current: &CurrentUser, id: i64) -> Result<Xlsx, AppError> {
    let f = managed(state, current, id).await?;
    let schema = schema_of(&f);
    let fields: Vec<&Field> = schema.fields.iter().filter(|x| x.kind != FieldKind::Section).collect();
    let rows = form_submission::Entity::find()
        .filter(form_submission::Column::FormId.eq(id))
        .order_by_desc(form_submission::Column::Id)
        .limit(excel::MAX_EXPORT_ROWS)
        .all(&state.db)
        .await?;
    let names = usernames(state, rows.iter().map(|r| r.user_id)).await?;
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

pub async fn open_fill(state: &AppState, current: &CurrentUser, key: &str) -> Result<OpenForm, AppError> {
    let f = open(state, current, key).await?;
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
    Ok(OpenForm { key: f.key, name: f.name, description: f.description, schema, dicts })
}

pub async fn submit(
    state: &AppState,
    current: &CurrentUser,
    key: &str,
    body: Map<String, Value>,
) -> Result<i64, AppError> {
    let f = open(state, current, key).await?;
    let schema = schema_of(&f);
    let dicts = dict_values(state, &schema).await?;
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
    Ok(saved.id)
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
