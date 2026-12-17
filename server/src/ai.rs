//! AI assist: asks a language model for JSON that matches a schema (a form, a code generator
//! spec). Claude through the Anthropic API by default; any OpenAI-compatible endpoint also works.
//!
//! - `ANTHROPIC_API_KEY` turns it on with Claude (`ANTHROPIC_BASE_URL` for a proxy).
//! - `OPENAI_API_KEY` + `OPENAI_BASE_URL` use an OpenAI-compatible server instead.
//! - `AI_MODEL` picks the model; `AI_PROVIDER=anthropic|openai` settles it when both keys are set.

use std::time::Duration;

use serde_json::{Value, json};

use crate::error::AppError;

pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
const ANTHROPIC_VERSION: &str = "2026-10-21";
/// Re-runs a request the model declines on a fallback model, inside the same call.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Models that take `fallbacks: "default"`.
const FALLBACK_MODELS: &[&str] =
    &["claude-opus-5-5", "claude-opus-5", "claude-fable-5-2", "claude-fable-5-1", "claude-sonnet-5-5"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Anthropic,
    OpenAi,
}

impl Provider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
        }
    }
}

pub struct Ai {
    pub provider: Provider,
    pub model: String,
    base_url: String,
    key: String,
    http: reqwest::Client,
}

impl std::fmt::Debug for Ai {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ai").field("provider", &self.provider).field("model", &self.model).finish_non_exhaustive()
    }
}

impl Ai {
    pub fn new(provider: Provider, base_url: &str, key: &str, model: Option<&str>) -> anyhow::Result<Self> {
        let model = match (model.filter(|m| !m.is_empty()), provider) {
            (Some(m), _) => m.to_owned(),
            (None, Provider::Anthropic) => DEFAULT_MODEL.to_owned(),
            (None, Provider::OpenAi) => anyhow::bail!("OPENAI_API_KEY needs AI_MODEL"),
        };
        Ok(Self {
            provider,
            model,
            base_url: base_url.trim_end_matches('/').to_owned(),
            key: key.to_owned(),
            // Long answers with thinking can take minutes.
            http: reqwest::Client::builder().timeout(Duration::from_secs(600)).build()?,
        })
    }

    /// From the environment; `None` when no key is set.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let model = var("AI_MODEL");
        let anthropic = var("ANTHROPIC_API_KEY");
        let openai = var("OPENAI_API_KEY");
        let provider = match var("AI_PROVIDER").as_deref() {
            Some("anthropic") => Some(Provider::Anthropic),
            Some("openai") => Some(Provider::OpenAi),
            Some(other) => anyhow::bail!("AI_PROVIDER must be anthropic or openai, not {other}"),
            None if anthropic.is_some() => Some(Provider::Anthropic),
            None if openai.is_some() => Some(Provider::OpenAi),
            None => None,
        };
        Ok(match provider {
            None => None,
            Some(Provider::Anthropic) => {
                let key = anthropic.ok_or_else(|| anyhow::anyhow!("AI_PROVIDER=anthropic needs ANTHROPIC_API_KEY"))?;
                let base = var("ANTHROPIC_BASE_URL").unwrap_or_else(|| "https://api.anthropic.com".into());
                Some(Self::new(Provider::Anthropic, &base, &key, model.as_deref())?)
            }
            Some(Provider::OpenAi) => {
                let key = openai.ok_or_else(|| anyhow::anyhow!("AI_PROVIDER=openai needs OPENAI_API_KEY"))?;
                let base = var("OPENAI_BASE_URL").unwrap_or_else(|| "https://api.openai.com/v1".into());
                Some(Self::new(Provider::OpenAi, &base, &key, model.as_deref())?)
            }
        })
    }

    /// Asks for one JSON object matching `schema`.
    pub async fn json(&self, system: &str, prompt: &str, schema: &Value) -> Result<Value, AppError> {
        let text = match self.provider {
            Provider::Anthropic => self.anthropic(system, prompt, schema).await?,
            Provider::OpenAi => self.openai(system, prompt, schema).await?,
        };
        parse_json(&text).ok_or_else(|| AppError::BadGateway("the model did not answer with JSON".into()))
    }

    async fn anthropic(&self, system: &str, prompt: &str, schema: &Value) -> Result<String, AppError> {
        let mut body = json!({
            "model": self.model,
            "max_tokens": 16000,
            "system": system,
            "messages": [{"role": "user", "content": prompt}],
            "output_config": {"effort": "medium", "format": {"type": "json_schema", "schema": schema}},
        });
        let mut req = self
            .http
            .post(format!("{}/v1/messages", self.base_url))
            .header("x-api-key", &self.key)
            .header("anthropic-version", ANTHROPIC_VERSION);
        if FALLBACK_MODELS.contains(&self.model.as_str()) {
            body["fallbacks"] = json!("default");
            req = req.header("anthropic-beta", FALLBACK_BETA);
        }
        let res: Value = send(req.json(&body)).await?;
        match res["stop_reason"].as_str() {
            Some("refusal") => return Err(AppError::bad_request("the model declined this request")),
            Some("max_tokens") => return Err(AppError::BadGateway("the answer was cut off; ask for less".into())),
            _ => {}
        }
        let text: String = res["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect();
        Ok(text)
    }

    async fn openai(&self, system: &str, prompt: &str, schema: &Value) -> Result<String, AppError> {
        // Compatible servers differ in what structured output they take; JSON mode plus the schema
        // in the prompt works almost everywhere.
        let system = format!("{system}\n\nAnswer with one JSON object that matches this JSON Schema:\n{schema}");
        let body = json!({
            "model": self.model,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}],
            "response_format": {"type": "json_object"},
        });
        let req = self.http.post(format!("{}/chat/completions", self.base_url)).bearer_auth(&self.key).json(&body);
        let res: Value = send(req).await?;
        Ok(res["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_owned())
    }
}

async fn send(req: reqwest::RequestBuilder) -> Result<Value, AppError> {
    let res = req.send().await.map_err(|e| AppError::BadGateway(format!("cannot reach the model: {e}")))?;
    let status = res.status();
    let body: Value = res.json().await.map_err(|e| AppError::BadGateway(format!("bad answer from the model: {e}")))?;
    if !status.is_success() {
        let msg = body["error"]["message"].as_str().unwrap_or("request failed");
        return Err(AppError::BadGateway(format!("model API {status}: {msg}")));
    }
    Ok(body)
}

/// The JSON object in a reply, also when wrapped in a code fence or prose.
fn parse_json(text: &str) -> Option<Value> {
    let text = text.trim();
    if let Ok(v @ Value::Object(_)) = serde_json::from_str(text) {
        return Some(v);
    }
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(&text[start..=end]).ok().filter(Value::is_object)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_found_in_replies() {
        assert_eq!(parse_json(r#"{"a":1}"#), Some(json!({"a": 1})));
        assert_eq!(parse_json("Here:\n```json\n{\"a\": [1]}\n```"), Some(json!({"a": [1]})));
        assert_eq!(parse_json("no"), None);
    }
}
