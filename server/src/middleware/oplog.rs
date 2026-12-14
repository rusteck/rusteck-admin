use std::{net::SocketAddr, time::Instant};

use axum::{
    extract::{ConnectInfo, OriginalUri, Request, State},
    http::{HeaderMap, Method, header::USER_AGENT},
    middleware::Next,
    response::Response,
};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, Set};

use super::CurrentUser;
use crate::{entity::operation_log, state::AppState};

fn client_ip(headers: &HeaderMap, req: &Request) -> Option<String> {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_string())
        .or_else(|| req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string()))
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
    let ip = client_ip(req.headers(), &req);
    let user_agent = req.headers().get(USER_AGENT).and_then(|v| v.to_str().ok()).map(String::from);

    let response = next.run(req).await;

    let log = operation_log::ActiveModel {
        user_id: Set(user.as_ref().map(|u| u.id)),
        username: Set(user.map(|u| u.username)),
        method: Set(method),
        path: Set(path),
        status: Set(response.status().as_u16() as i32),
        latency_ms: Set(started.elapsed().as_millis() as i64),
        ip: Set(ip),
        user_agent: Set(user_agent),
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
