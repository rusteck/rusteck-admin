//! MCP server: lets an AI client (Claude Code, Claude Desktop, any MCP client) use the admin API.
//!
//! `POST /api/mcp` speaks MCP's Streamable HTTP transport, statelessly: each JSON-RPC request gets
//! one JSON response. The client signs in like any API caller (an API token in
//! `Authorization: Bearer`), and every tool call goes through the same router, so the caller's
//! permissions, the token's scopes and rate limit, and the operation log all apply.

use axum::{
    Json,
    body::{Body, to_bytes},
    extract::State,
    http::{HeaderMap, Method, Request, StatusCode, header},
    response::{IntoResponse, Response},
};
use sea_orm::{EntityTrait, QueryOrder};
use serde_json::{Value, json};
use tower::ServiceExt;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{entity::api, middleware::CurrentUser, state::AppState};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(mcp))
}

const PROTOCOL: &str = "2025-06-18";
/// Tool results larger than this are cut, so one call can't flood the model's context.
const MAX_RESULT: usize = 60_000;

fn tools() -> Value {
    json!([
        {
            "name": "list_endpoints",
            "description": "List the admin API endpoints you are allowed to call, with what each does. \
                Call this first to find the endpoint for a task.",
            "inputSchema": {
                "type": "object",
                "properties": {"keyword": {"type": "string", "description": "Only endpoints whose path, group or description contains this."}},
            },
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "call_endpoint",
            "description": "Call one admin API endpoint as the signed-in user. Responses are JSON \
                {code, msg, data}; lists take page and page_size query parameters. Endpoints that \
                change data (POST/PUT/DELETE) really change it.",
            "inputSchema": {
                "type": "object",
                "required": ["method", "path"],
                "properties": {
                    "method": {"type": "string", "enum": ["GET", "POST", "PUT", "DELETE"]},
                    "path": {"type": "string", "description": "Path from list_endpoints with its {params} filled in, e.g. /api/users/3."},
                    "query": {"type": "object", "description": "Query parameters.", "additionalProperties": {"type": ["string", "number", "boolean"]}},
                    "body": {"description": "JSON body for POST/PUT/DELETE."},
                },
            },
        },
    ])
}

fn reply(id: &Value, result: Value) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

fn rpc_error(id: &Value, code: i64, message: impl Into<String>) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})).into_response()
}

fn tool_text(text: String, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

/// MCP endpoint (Streamable HTTP, JSON responses)
#[utoipa::path(post, path = "/mcp", tag = "mcp", request_body = Object, security(("bearer" = [])),
    responses((status = 200, body = Object)))]
async fn mcp(
    State(state): State<AppState>,
    current: CurrentUser,
    headers: HeaderMap,
    Json(msg): Json<Value>,
) -> Response {
    if msg.is_array() {
        return rpc_error(&Value::Null, -32600, "batches are not supported");
    }
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let method = msg["method"].as_str().unwrap_or_default();
    // Notifications and responses from the client need no answer.
    if msg.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    match method {
        "initialize" => {
            let version = msg["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL);
            reply(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "rusteck", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "Admin API of a rusteck site. Use list_endpoints to find an endpoint, then call_endpoint.",
                }),
            )
        }
        "ping" => reply(&id, json!({})),
        "tools/list" => reply(&id, json!({"tools": tools()})),
        "tools/call" => {
            let args = &msg["params"]["arguments"];
            let result = match msg["params"]["name"].as_str().unwrap_or_default() {
                "list_endpoints" => list_endpoints(&state, &current, args["keyword"].as_str()).await,
                "call_endpoint" => call_endpoint(&state, &headers, args).await,
                other => return rpc_error(&id, -32602, format!("unknown tool {other}")),
            };
            reply(&id, result)
        }
        _ => rpc_error(&id, -32601, format!("method {method} not found")),
    }
}

async fn list_endpoints(state: &AppState, current: &CurrentUser, keyword: Option<&str>) -> Value {
    let (apis, perms) = match (
        api::Entity::find().order_by_asc(api::Column::ApiGroup).order_by_asc(api::Column::Path).all(&state.db).await,
        state.cache.perm_index(&state.db).await,
    ) {
        (Ok(a), Ok(p)) => (a, p),
        _ => return tool_text("could not read the endpoint list".into(), true),
    };
    let kw = keyword.map(str::to_lowercase).filter(|k| !k.is_empty());
    let lines: Vec<String> = apis
        .iter()
        .filter(|a| a.path != "/api/mcp")
        .filter(|a| current.is_admin || perms.allows(&current.role_ids, &a.method, &a.path))
        .filter(|a| {
            kw.as_ref().is_none_or(|k| {
                [&a.path, &a.api_group, &a.description].iter().any(|s| s.to_lowercase().contains(k.as_str()))
            })
        })
        .map(|a| format!("{} {} [{}] {}", a.method, a.path, a.api_group, a.description))
        .collect();
    if lines.is_empty() {
        return tool_text("no endpoints match".into(), false);
    }
    tool_text(lines.join("\n"), false)
}

async fn call_endpoint(state: &AppState, headers: &HeaderMap, args: &Value) -> Value {
    let method = args["method"].as_str().unwrap_or_default().to_ascii_uppercase();
    let Ok(method) = method.parse::<Method>() else { return tool_text("bad method".into(), true) };
    if ![Method::GET, Method::POST, Method::PUT, Method::DELETE].contains(&method) {
        return tool_text("method must be GET, POST, PUT or DELETE".into(), true);
    }
    let path = args["path"].as_str().unwrap_or_default();
    if !path.starts_with("/api/")
        || path.starts_with("/api/mcp")
        || path.contains("..")
        || path.contains('?')
        || path.contains('#')
    {
        return tool_text("path must be an /api/ endpoint from list_endpoints, without a query string".into(), true);
    }
    let mut uri = path.to_owned();
    if let Some(query) = args["query"].as_object().filter(|q| !q.is_empty()) {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in query {
            let v = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            ser.append_pair(k, &v);
        }
        uri = format!("{uri}?{}", ser.finish());
    }
    let Some(app) = state.app.get() else { return tool_text("not ready".into(), true) };
    let mut req = Request::builder().method(method.clone()).uri(&uri);
    // The caller's own credentials: the call is made as them.
    for name in [header::AUTHORIZATION, header::ACCEPT_LANGUAGE] {
        if let Some(v) = headers.get(&name) {
            req = req.header(name, v);
        }
    }
    let body = match args.get("body").filter(|b| !b.is_null()) {
        Some(b) if method != Method::GET => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(b.to_string())
        }
        _ => Body::empty(),
    };
    let Ok(req) = req.body(body) else { return tool_text("bad request".into(), true) };
    let res = match app.clone().oneshot(req).await {
        Ok(r) => r,
        Err(e) => match e {},
    };
    let status = res.status();
    let kind = res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
    if kind.starts_with("text/event-stream") {
        return tool_text("that endpoint is a live stream; it can't be read here".into(), true);
    }
    let bytes = to_bytes(res.into_body(), 20 * 1024 * 1024).await.unwrap_or_default();
    let text = if kind.starts_with("application/json") || kind.starts_with("text/") {
        let mut s = String::from_utf8_lossy(&bytes).into_owned();
        if s.len() > MAX_RESULT {
            let mut cut = MAX_RESULT;
            while !s.is_char_boundary(cut) {
                cut -= 1;
            }
            s.truncate(cut);
            s.push_str("\n… (cut; ask for a smaller page)");
        }
        s
    } else {
        format!("{} bytes of {kind} (a file; download it from the admin instead)", bytes.len())
    };
    tool_text(format!("HTTP {}\n{text}", status.as_u16()), !status.is_success())
}
