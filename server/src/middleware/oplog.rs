use std::time::Instant;

use axum::{
    body::{Body, Bytes, to_bytes},
    extract::{OriginalUri, Request, State},
    http::{HeaderMap, Method, header::CONTENT_TYPE},
    middleware::Next,
    response::Response,
};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, Set};
use serde_json::Value;

use super::CurrentUser;
use crate::{client::ClientInfo, entity::operation_log, state::AppState};

/// Largest body kept in a log entry.
const MAX_LOGGED: usize = 4096;
/// Bodies above this are passed through without being read (uploads).
const MAX_BUFFERED: usize = 1024 * 1024;

/// Keys whose values never reach the log.
const SECRET_KEYS: &[&str] = &["password", "old_password", "new_password", "confirm", "captcha", "secret", "token"];

fn mask(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if SECRET_KEYS.iter().any(|s| k.to_lowercase().contains(s)) {
                    *v = Value::String("******".into());
                } else {
                    mask(v);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(mask),
        _ => {}
    }
}

fn is_json(headers: &HeaderMap) -> bool {
    headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/json"))
}

fn content_length(headers: &HeaderMap) -> Option<usize> {
    headers.get(axum::http::header::CONTENT_LENGTH)?.to_str().ok()?.parse().ok()
}

/// The text to log for a JSON body: secrets masked, cut to [`MAX_LOGGED`] bytes.
pub fn loggable(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let text = match serde_json::from_slice::<Value>(bytes) {
        Ok(mut v) => {
            mask(&mut v);
            v.to_string()
        }
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    };
    if text.len() <= MAX_LOGGED {
        return Some(text);
    }
    let mut end = MAX_LOGGED;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Some(format!("{}…", &text[..end]))
}

/// Reads a small JSON body so it can be logged, and returns it to be passed on. Anything else
/// (uploads, large or unknown bodies) is left untouched.
async fn take_json(headers: &HeaderMap, body: Body) -> (Body, Option<String>) {
    if !is_json(headers) || content_length(headers).is_some_and(|n| n > MAX_BUFFERED) {
        return (body, None);
    }
    match to_bytes(body, MAX_BUFFERED).await {
        Ok(bytes) => {
            let logged = loggable(&bytes);
            (Body::from(bytes), logged)
        }
        Err(_) => (Body::from(Bytes::new()), None),
    }
}

/// Records every write request (anything but GET/HEAD/OPTIONS) after it completes.
pub async fn record(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        return next.run(req).await;
    }
    let started = Instant::now();
    let method = req.method().to_string();
    // Inside a nested router `uri()` has the prefix stripped; log the full path.
    let path = req.extensions().get::<OriginalUri>().map_or(req.uri().path(), |u| u.path()).to_string();
    let user = req.extensions().get::<CurrentUser>().cloned();
    let ClientInfo { ip, user_agent, .. } = ClientInfo::from_parts(req.headers(), req.extensions());
    let (parts, body) = req.into_parts();
    let (body, request_body) = take_json(&parts.headers, body).await;
    let req = Request::from_parts(parts, body);

    let response = next.run(req).await;
    let (parts, body) = response.into_parts();
    let (body, response_body) = take_json(&parts.headers, body).await;
    let response = Response::from_parts(parts, body);

    let log = operation_log::ActiveModel {
        user_id: Set(user.as_ref().map(|u| u.id)),
        username: Set(user.map(|u| u.username)),
        method: Set(method),
        path: Set(path),
        status: Set(response.status().as_u16() as i32),
        latency_ms: Set(started.elapsed().as_millis() as i64),
        ip: Set(ip),
        user_agent: Set(user_agent),
        request_body: Set(request_body),
        response_body: Set(response_body),
        created_at: Set(Utc::now().into()),
        ..Default::default()
    };
    tokio::spawn(async move {
        if let Err(e) = log.insert(&state.db).await {
            tracing::warn!(error = %e, "failed to write operation log");
        }
    });
    response
}

#[cfg(test)]
mod tests {
    use super::loggable;

    #[test]
    fn masks_secrets_and_truncates() {
        let logged = loggable(br#"{"username":"a","password":"p","nested":{"new_password":"x"}}"#).unwrap();
        assert!(!logged.contains("\"p\"") && !logged.contains("\"x\""), "{logged}");
        assert!(logged.contains("******"));
        let big = format!(r#"{{"a":"{}"}}"#, "é".repeat(5000));
        let logged = loggable(big.as_bytes()).unwrap();
        assert!(logged.len() <= 4096 + 3 && logged.ends_with('…'));
    }
}
