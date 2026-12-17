//! Liveness, readiness (public) and Prometheus metrics (permission-checked).

use std::sync::LazyLock;

use axum::{
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, PaginatorTrait, QueryFilter, Statement};
use serde::Serialize;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{entity::queue_job, queue, state::AppState};

static START_UNIX: LazyLock<f64> =
    LazyLock::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());

pub fn touch_start_time() {
    LazyLock::force(&START_UNIX);
}

/// Probes for load balancers / orchestrators — no secrets, no queue internals.
pub fn public_routes() -> OpenApiRouter<AppState> {
    touch_start_time();
    OpenApiRouter::new().routes(routes!(healthz)).routes(routes!(readyz))
}

/// Prometheus scrape endpoint — same RBAC gate as other system APIs.
pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(metrics))
}

#[derive(Serialize)]
struct HealthStatus {
    status: &'static str,
}

#[utoipa::path(get, path = "/healthz", tag = "system")]
async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, axum::Json(HealthStatus { status: "ok" }))
}

#[utoipa::path(get, path = "/readyz", tag = "system")]
async fn readyz(State(state): State<AppState>) -> Response {
    let sql = Statement::from_string(state.db.get_database_backend(), "SELECT 1".to_owned());
    match state.db.query_one_raw(sql).await {
        Ok(_) => (StatusCode::OK, axum::Json(HealthStatus { status: "ok" })).into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "readiness check failed");
            (StatusCode::SERVICE_UNAVAILABLE, axum::Json(HealthStatus { status: "unavailable" })).into_response()
        }
    }
}

#[utoipa::path(get, path = "/metrics", tag = "system", security(("bearer" = [])),
    summary = "Prometheus metrics (auth required)")]
async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    let db_ok = db_ping(&state).await as u64;
    let pending = count_status(&state, queue::PENDING).await;
    let failed = count_status(&state, queue::FAILED).await;
    let start = *START_UNIX;
    let body = format!(
        "\
# HELP rusteck_up Process is running.\n\
# TYPE rusteck_up gauge\n\
rusteck_up 1\n\
# HELP rusteck_db_ok Database answers SELECT 1.\n\
# TYPE rusteck_db_ok gauge\n\
rusteck_db_ok {db_ok}\n\
# HELP rusteck_queue_pending Queue jobs waiting to run.\n\
# TYPE rusteck_queue_pending gauge\n\
rusteck_queue_pending {pending}\n\
# HELP rusteck_queue_failed Queue jobs in failed state.\n\
# TYPE rusteck_queue_failed gauge\n\
rusteck_queue_failed {failed}\n\
# HELP rusteck_start_time_seconds Unix time when the process started.\n\
# TYPE rusteck_start_time_seconds gauge\n\
rusteck_start_time_seconds {start}\n"
    );
    ([(header::CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")], body)
}

async fn db_ping(state: &AppState) -> bool {
    let sql = Statement::from_string(state.db.get_database_backend(), "SELECT 1".to_owned());
    state.db.query_one_raw(sql).await.is_ok()
}

async fn count_status(state: &AppState, status: &str) -> u64 {
    queue_job::Entity::find().filter(queue_job::Column::Status.eq(status)).count(&state.db).await.unwrap_or(0)
}
