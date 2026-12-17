//! The background task queue, for whoever runs the installation; see [`crate::queue`].

use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, FixedOffset, SubsecRound, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder,
    Set,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery};
use crate::{
    entity::queue_job,
    error::{ApiResult, ok},
    queue::{DONE, FAILED, PENDING, RUNNING},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list, remove)).routes(routes!(retry)).routes(routes!(overview))
}

#[derive(Serialize, ToSchema)]
pub struct QueueJobVo {
    pub id: i64,
    pub task: String,
    /// `None` when it holds a secret.
    pub payload: Option<String>,
    pub status: String,
    pub attempts: i32,
    pub max_attempts: i32,
    pub priority: i32,
    pub run_at: DateTime<FixedOffset>,
    pub message: Option<String>,
    pub user_id: Option<i64>,
    pub created_at: DateTime<FixedOffset>,
    pub started_at: Option<DateTime<FixedOffset>>,
    pub finished_at: Option<DateTime<FixedOffset>>,
}

impl From<queue_job::Model> for QueueJobVo {
    fn from(j: queue_job::Model) -> Self {
        Self {
            id: j.id,
            task: j.task,
            payload: (!j.sensitive).then_some(j.payload),
            status: j.status,
            attempts: j.attempts,
            max_attempts: j.max_attempts,
            priority: j.priority,
            run_at: j.run_at,
            message: j.message,
            user_id: j.user_id,
            created_at: j.created_at,
            started_at: j.started_at,
            finished_at: j.finished_at,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct QueueQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// `pending`, `running`, `done` or `failed`.
    pub status: Option<String>,
    pub task: Option<String>,
}

/// Background tasks, newest first
#[utoipa::path(get, path = "/queue", tag = "queue", params(QueueQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<QueueJobVo>)))]
async fn list(State(state): State<AppState>, Query(q): Query<QueueQuery>) -> ApiResult<PageData<QueueJobVo>> {
    let (page, page_size) = PageQuery { page: q.page, page_size: q.page_size, keyword: None }.bounds();
    let given = |v: Option<String>| v.filter(|s| !s.is_empty());
    let found = queue_job::Entity::find()
        .filter(
            Condition::all()
                .add_option(given(q.status).map(|s| queue_job::Column::Status.eq(s)))
                .add_option(given(q.task).map(|t| queue_job::Column::Task.eq(t))),
        )
        .order_by_desc(queue_job::Column::Id)
        .paginate(&state.db, page_size);
    let total = found.num_items().await?;
    let list = found.fetch_page(page - 1).await?.into_iter().map(Into::into).collect();
    ok(PageData { list, total, page, page_size })
}

#[derive(Serialize, ToSchema)]
pub struct TaskVo {
    pub key: String,
    pub description: String,
    pub max_attempts: i32,
}

#[derive(Serialize, ToSchema)]
pub struct QueueOverview {
    pub pending: u64,
    pub running: u64,
    pub done: u64,
    pub failed: u64,
    pub tasks: Vec<TaskVo>,
}

/// How many tasks wait, run, finished and failed, and the kinds there are
#[utoipa::path(get, path = "/queue/overview", tag = "queue", security(("bearer" = [])),
    responses((status = 200, body = QueueOverview)))]
async fn overview(State(state): State<AppState>) -> ApiResult<QueueOverview> {
    let count =
        |status: &'static str| queue_job::Entity::find().filter(queue_job::Column::Status.eq(status)).count(&state.db);
    ok(QueueOverview {
        pending: count(PENDING).await?,
        running: count(RUNNING).await?,
        done: count(DONE).await?,
        failed: count(FAILED).await?,
        tasks: state
            .queue
            .all()
            .map(|t| TaskVo { key: t.key.into(), description: t.description.into(), max_attempts: t.max_attempts })
            .collect(),
    })
}

/// Try failed tasks again; returns how many (one whose secret was erased can't be)
#[utoipa::path(post, path = "/queue/retry", tag = "queue", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = usize)))]
async fn retry(State(state): State<AppState>, Json(req): Json<IdsBody>) -> ApiResult<usize> {
    let failed = queue_job::Entity::find()
        .filter(queue_job::Column::Id.is_in(req.ids))
        .filter(queue_job::Column::Status.eq(FAILED))
        .filter(queue_job::Column::Sensitive.eq(false))
        .all(&state.db)
        .await?;
    let count = failed.len();
    for job in failed {
        // Attempts keep counting (they tell runs apart), so the limit moves instead.
        let more = state.queue.get(&job.task).map_or(1, |t| t.max_attempts);
        let limit = job.attempts + more;
        let mut am = job.into_active_model();
        am.status = Set(PENDING.into());
        am.max_attempts = Set(limit);
        am.run_at = Set(Utc::now().trunc_subsecs(0).into());
        am.finished_at = Set(None);
        am.update(&state.db).await?;
    }
    state.queue.wake();
    ok(count)
}

/// Delete tasks; running ones stay
#[utoipa::path(delete, path = "/queue", tag = "queue", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn remove(State(state): State<AppState>, Json(req): Json<IdsBody>) -> ApiResult<u64> {
    let gone = queue_job::Entity::delete_many()
        .filter(queue_job::Column::Id.is_in(req.ids))
        .filter(queue_job::Column::Status.ne(RUNNING))
        .exec(&state.db)
        .await?;
    ok(gone.rows_affected)
}
