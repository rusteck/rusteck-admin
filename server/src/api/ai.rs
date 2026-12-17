//! "Generate with AI": a form or a code generator spec from a description in plain words.
//!
//! The model is asked for JSON matching a schema; the answer is then checked like one typed by
//! hand, and asked for again once (with the error) when it doesn't pass.

use axum::{Json, extract::State};
use sea_orm::{EntityTrait, QueryOrder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::forms::Schema;
use crate::{
    ai::Ai,
    codegen::Spec,
    entity::dict,
    error::{ApiResult, AppError, ok},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(generate_form)).routes(routes!(generate_spec))
}

pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(status))
}

const MAX_PROMPT: usize = 4000;

#[derive(Serialize, ToSchema)]
pub struct AiStatus {
    pub enabled: bool,
    pub provider: Option<&'static str>,
    pub model: Option<String>,
}

/// Whether AI assist is configured
#[utoipa::path(get, path = "/ai/status", tag = "ai", security(("bearer" = [])), responses((status = 200, body = AiStatus)))]
async fn status(State(state): State<AppState>) -> ApiResult<AiStatus> {
    let ai = state.ai.as_deref();
    ok(AiStatus {
        enabled: ai.is_some(),
        provider: ai.map(|a| a.provider.as_str()),
        model: ai.map(|a| a.model.clone()),
    })
}

#[derive(Deserialize, ToSchema)]
pub struct PromptReq {
    pub prompt: String,
}

fn model(state: &AppState) -> Result<&Ai, AppError> {
    state
        .ai
        .as_deref()
        .ok_or_else(|| AppError::bad_request("AI is not configured: set ANTHROPIC_API_KEY (or OPENAI_API_KEY)"))
}

fn prompt_of(req: &PromptReq) -> Result<&str, AppError> {
    let p = req.prompt.trim();
    if p.is_empty() || p.chars().count() > MAX_PROMPT {
        return Err(AppError::bad_request(format!("describe it in 1–{MAX_PROMPT} characters")));
    }
    Ok(p)
}

/// Dictionaries the model may use for choices: "code (name)" lines.
async fn dict_list(state: &AppState) -> Result<String, AppError> {
    let dicts = dict::Entity::find().order_by_asc(dict::Column::Code).all(&state.db).await?;
    if dicts.is_empty() {
        return Ok("(none)".into());
    }
    Ok(dicts.iter().map(|d| format!("- {} ({})", d.code, d.name)).collect::<Vec<_>>().join("\n"))
}

/// Asks, checks with `check`, and asks once more with the error if it fails.
async fn ask<T>(
    ai: &Ai,
    system: &str,
    prompt: &str,
    schema: &Value,
    check: impl Fn(Value) -> Result<T, String>,
) -> Result<T, AppError> {
    let first = ai.json(system, prompt, schema).await?;
    match check(first.clone()) {
        Ok(v) => Ok(v),
        Err(e) => {
            let retry =
                format!("{prompt}\n\nYour previous answer was:\n{first}\nIt was rejected: {e}. Answer again, fixed.");
            check(ai.json(system, &retry, schema).await?)
                .map_err(|e| AppError::BadGateway(format!("the model's answer was invalid: {e}")))
        }
    }
}

const FIELD_KINDS: &[&str] = &[
    "text", "textarea", "number", "email", "phone", "select", "radio", "checkbox", "switch", "date", "datetime",
    "section",
];

fn form_schema() -> Value {
    let str_ = json!({"type": "string"});
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "key", "description", "fields"],
        "properties": {
            "name": str_, "key": str_, "description": str_,
            "fields": {"type": "array", "items": {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "name", "label", "required"],
                "properties": {
                    "kind": {"type": "string", "enum": FIELD_KINDS},
                    "name": str_, "label": str_, "required": {"type": "boolean"},
                    "placeholder": str_, "help": str_, "dict": str_,
                    "width": {"type": "string", "enum": ["full", "half"]},
                    "min": {"type": "number"}, "max": {"type": "number"},
                    "options": {"type": "array", "items": {
                        "type": "object", "additionalProperties": false, "required": ["label", "value"],
                        "properties": {"label": str_, "value": str_},
                    }},
                },
            }},
        },
    })
}

#[derive(Serialize, ToSchema)]
pub struct GeneratedForm {
    pub name: String,
    pub key: String,
    pub description: String,
    pub schema: Schema,
}

/// Draft a form from a description
#[utoipa::path(post, path = "/ai/forms", tag = "ai", request_body = PromptReq, security(("bearer" = [])),
    responses((status = 200, body = GeneratedForm)))]
async fn generate_form(State(state): State<AppState>, Json(req): Json<PromptReq>) -> ApiResult<GeneratedForm> {
    let ai = model(&state)?;
    let prompt = prompt_of(&req)?;
    let system = format!(
        "You design forms for a web admin. Given a description, return the form: a short name, a key \
         (lowercase letters, digits and -), a one-sentence description, and its fields in order.\n\
         Field rules: `name` is snake_case and unique; `label` is shown to people, in the language of the \
         description; use `section` (no name) to group long forms; select/radio/checkbox need `options` \
         (value: short snake_case) unless a dictionary below fits, then set `dict` to its code instead; \
         `width: half` pairs two short fields on a row; `min`/`max` bound numbers (or text length, or the \
         number of checkboxes picked). Mark only what is truly needed as required.\n\nDictionaries:\n{}",
        dict_list(&state).await?
    );
    let form = ask(ai, &system, prompt, &form_schema(), |v| {
        let schema: Schema =
            serde_json::from_value(json!({"fields": v["fields"]})).map_err(|e| format!("bad fields: {e}"))?;
        schema.check()?;
        let key: String = v["key"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(64)
            .collect();
        Ok(GeneratedForm {
            name: v["name"].as_str().unwrap_or_default().to_owned(),
            key: if key.is_empty() { "form".into() } else { key },
            description: v["description"].as_str().unwrap_or_default().to_owned(),
            schema,
        })
    })
    .await?;
    ok(form)
}

const COLUMN_KINDS: &[&str] = &["string", "text", "int", "big_int", "float", "bool", "date", "date_time"];

fn spec_schema() -> Value {
    let str_ = json!({"type": "string"});
    let bool_ = json!({"type": "boolean"});
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "title", "description", "icon", "fields"],
        "properties": {
            "name": str_, "title": str_, "description": str_, "icon": str_,
            "fields": {"type": "array", "items": {
                "type": "object",
                "additionalProperties": false,
                "required": ["name", "title", "kind", "required", "searchable", "in_list", "filter"],
                "properties": {
                    "name": str_, "title": str_,
                    "kind": {"type": "string", "enum": COLUMN_KINDS},
                    "required": bool_, "searchable": bool_, "in_list": bool_, "filter": bool_,
                    "dict": str_,
                },
            }},
        },
    })
}

/// Draft a code generator spec from a description
#[utoipa::path(post, path = "/ai/codegen", tag = "ai", request_body = PromptReq, security(("bearer" = [])),
    responses((status = 200, body = Object)))]
async fn generate_spec(State(state): State<AppState>, Json(req): Json<PromptReq>) -> ApiResult<Value> {
    let ai = model(&state)?;
    let prompt = prompt_of(&req)?;
    let system = format!(
        "You design CRUD modules for a Rust + React admin's code generator. Given a description, return \
         one table: `name` (snake_case, ≤30 chars, singular or plural noun, becomes the URL and \
         permission prefix), `title` (menu title, in the language of the description), a one-sentence \
         `description`, an `icon` (a lucide-react icon name such as Box, Book, Calendar, ClipboardList, \
         CreditCard, Flag, Globe, Image, Layers, MapPin, MessageSquare, Newspaper, Tag, Truck, User, \
         Wallet), and its `fields`.\n\
         Field rules: `name` snake_case, unique, not id/created_at/updated_at (added automatically); \
         `kind` string (short text) or text (long text), int/big_int/float, bool, date, date_time; \
         `searchable` only for string/text fields people look things up by; `in_list` for the columns \
         worth seeing in the table (not long text); `filter` for a few fields people narrow the list \
         by; `dict` only on string fields, set to a dictionary code below when one fits.\n\nDictionaries:\n{}",
        dict_list(&state).await?
    );
    let spec = ask(ai, &system, prompt, &spec_schema(), |mut v| {
        // Empty strings mean "none" for the optional ones.
        if let Some(fields) = v["fields"].as_array_mut() {
            for f in fields {
                if f["dict"].as_str().is_some_and(str::is_empty) {
                    f["dict"] = Value::Null;
                }
            }
        }
        let spec: Spec = serde_json::from_value(v).map_err(|e| format!("bad spec: {e}"))?;
        spec.validate()?;
        Ok(spec)
    })
    .await?;
    ok(serde_json::to_value(spec).expect("serializes"))
}
