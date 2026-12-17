use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use utoipa::ToSchema;

use crate::error::{AppError, FieldError};

pub const MAX_FIELDS: usize = 100;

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
    pub(crate) fn has_choices(self) -> bool {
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

#[derive(Deserialize, ToSchema)]
pub struct FormReq {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub schema: Schema,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

impl FormReq {
    pub fn validate(&self) -> Result<(), AppError> {
        let mut fields = Vec::new();
        let key_ok = !self.key.is_empty()
            && self.key.len() <= 64
            && self.key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !key_ok {
            fields.push(FieldError {
                field: "key".into(),
                message: "key must be 1–64 letters, digits, - or _".into(),
            });
        }
        if self.name.trim().is_empty() {
            fields.push(FieldError { field: "name".into(), message: "name is required".into() });
        }
        if let Err(msg) = self.schema.check() {
            fields.push(FieldError { field: "schema".into(), message: msg });
        }
        if !fields.is_empty() {
            return Err(AppError::validation(fields));
        }
        Ok(())
    }
}

#[derive(Serialize, ToSchema)]
pub struct SubmissionVo {
    pub id: i64,
    pub data: Value,
    pub user_id: i64,
    pub username: String,
    pub created_at: DateTime<FixedOffset>,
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