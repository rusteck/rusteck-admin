use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder,
    Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{PageData, PageQuery, users::non_empty};
use crate::{
    entity::{job, job_log},
    error::{ApiResult, AppError, ok, ok_empty},
    jobs,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_jobs, create_job))
        .routes(routes!(update_job, delete_job))
        .routes(routes!(run_job))
        .routes(routes!(job_logs))
        .routes(routes!(list_handlers))
        .routes(routes!(preview_cron))
}

#[derive(Serialize, ToSchema)]
pub struct JobVo {
    pub id: i64,
    pub name: String,
    pub handler: String,
    pub cron: String,
    /// Human-readable schedule.
    pub schedule: String,
    pub args: String,
    pub enabled: bool,
    pub description: Option<String>,
    pub next_run_at: Option<DateTime<FixedOffset>>,
    pub last_run_at: Option<DateTime<FixedOffset>>,
    pub last_success: Option<bool>,
}

impl From<job::Model> for JobVo {
    fn from(j: job::Model) -> Self {
        Self {
            schedule: jobs::parse_cron(&j.cron).map(|c| c.describe()).unwrap_or_default(),
            id: j.id,
            name: j.name,
            handler: j.handler,
            cron: j.cron,
            args: j.args,
            enabled: j.enabled,
            description: j.description,
            next_run_at: j.next_run_at,
            last_run_at: j.last_run_at,
            last_success: j.last_success,
        }
    }
}

/// List jobs
#[utoipa::path(get, path = "/jobs", tag = "jobs", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = Vec<JobVo>)))]
async fn list_jobs(State(state): State<AppState>, Query(q): Query<PageQuery>) -> ApiResult<Vec<JobVo>> {
    let mut query = job::Entity::find().order_by_asc(job::Column::Id);
    if let Some(kw) = q.keyword() {
        query = query.filter(
            Condition::any().add(job::Column::Name.like(kw.clone())).add(job::Column::Handler.like(kw.clone())),
        );
    }
    ok(query.all(&state.db).await?.into_iter().map(JobVo::from).collect())
}

#[derive(Deserialize, ToSchema)]
pub struct JobReq {
    pub name: String,
    pub handler: String,
    pub cron: String,
    /// JSON object; empty means `{}`.
    #[serde(default)]
    pub args: String,
    pub enabled: bool,
    pub description: Option<String>,
}

impl JobReq {
    /// (args as normalized JSON, next run)
    fn validate(&self, state: &AppState) -> Result<(String, Option<DateTime<FixedOffset>>), AppError> {
        if self.name.trim().is_empty() {
            return Err(AppError::bad_request("name is required"));
        }
        if state.jobs.get(&self.handler).is_none() {
            return Err(AppError::bad_request(format!("unknown handler {}", self.handler)));
        }
        let next = jobs::next_run(&self.cron, Utc::now()).map_err(|e| AppError::bad_request(format!("cron: {e}")))?;
        let args = if self.args.trim().is_empty() { "{}" } else { self.args.trim() };
        let parsed: serde_json::Value =
            serde_json::from_str(args).map_err(|e| AppError::bad_request(format!("args must be JSON: {e}")))?;
        if !parsed.is_object() {
            return Err(AppError::bad_request("args must be a JSON object"));
        }
        Ok((parsed.to_string(), self.enabled.then_some(next)))
    }
}

/// Create job
#[utoipa::path(post, path = "/jobs", tag = "jobs", request_body = JobReq, security(("bearer" = [])))]
async fn create_job(State(state): State<AppState>, Json(req): Json<JobReq>) -> ApiResult<i64> {
    let (args, next) = req.validate(&state)?;
    let now = Utc::now();
    let created = job::ActiveModel {
        name: Set(req.name.trim().into()),
        handler: Set(req.handler),
        cron: Set(req.cron.trim().into()),
        args: Set(args),
        enabled: Set(req.enabled),
        description: Set(non_empty(req.description)),
        next_run_at: Set(next),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

async fn find(state: &AppState, id: i64) -> Result<job::Model, AppError> {
    job::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("job"))
}

/// Update job (re-plans its next run)
#[utoipa::path(put, path = "/jobs/{id}", tag = "jobs", request_body = JobReq, security(("bearer" = [])))]
async fn update_job(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<JobReq>) -> ApiResult<()> {
    let j = find(&state, id).await?;
    let (args, next) = req.validate(&state)?;
    let mut am = j.into_active_model();
    am.name = Set(req.name.trim().into());
    am.handler = Set(req.handler);
    am.cron = Set(req.cron.trim().into());
    am.args = Set(args);
    am.enabled = Set(req.enabled);
    am.description = Set(non_empty(req.description));
    am.next_run_at = Set(next);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete job and its run records
#[utoipa::path(delete, path = "/jobs/{id}", tag = "jobs", security(("bearer" = [])))]
async fn delete_job(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    let txn = state.db.begin().await?;
    job_log::Entity::delete_many().filter(job_log::Column::JobId.eq(id)).exec(&txn).await?;
    if job::Entity::delete_by_id(id).exec(&txn).await?.rows_affected == 0 {
        return Err(AppError::not_found("job"));
    }
    txn.commit().await?;
    ok_empty()
}

#[derive(Serialize, ToSchema)]
pub struct JobLogVo {
    pub id: i64,
    pub job_id: i64,
    pub trigger: String,
    pub success: bool,
    pub message: String,
    pub duration_ms: i64,
    pub started_at: DateTime<FixedOffset>,
}

impl From<job_log::Model> for JobLogVo {
    fn from(l: job_log::Model) -> Self {
        Self {
            id: l.id,
            job_id: l.job_id,
            trigger: l.trigger,
            success: l.success,
            message: l.message,
            duration_ms: l.duration_ms,
            started_at: l.started_at,
        }
    }
}

/// Run a job now and wait for it
#[utoipa::path(post, path = "/jobs/{id}/run", tag = "jobs", security(("bearer" = [])),
    responses((status = 200, body = JobLogVo)))]
async fn run_job(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<JobLogVo> {
    let j = find(&state, id).await?;
    ok(jobs::run(&state, &j, "manual").await?.into())
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct JobLogQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

/// Runs of a job, newest first
#[utoipa::path(get, path = "/jobs/{id}/logs", tag = "jobs", params(JobLogQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<JobLogVo>)))]
async fn job_logs(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<JobLogQuery>,
) -> ApiResult<PageData<JobLogVo>> {
    let (page, page_size) = PageQuery { page: q.page, page_size: q.page_size, keyword: None }.bounds();
    let paginator = job_log::Entity::find()
        .filter(job_log::Column::JobId.eq(id))
        .order_by_desc(job_log::Column::Id)
        .paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let list = paginator.fetch_page(page - 1).await?.into_iter().map(JobLogVo::from).collect();
    ok(PageData { list, total, page, page_size })
}

#[derive(Serialize, ToSchema)]
pub struct HandlerVo {
    pub key: String,
    pub description: String,
    pub args_example: String,
}

/// Handlers a job can run
#[utoipa::path(get, path = "/jobs/handlers", tag = "jobs", security(("bearer" = [])),
    responses((status = 200, body = Vec<HandlerVo>)))]
async fn list_handlers(State(state): State<AppState>) -> ApiResult<Vec<HandlerVo>> {
    ok(state
        .jobs
        .all()
        .map(|h| HandlerVo {
            key: h.key.into(),
            description: h.description.into(),
            args_example: h.args_example.into(),
        })
        .collect())
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CronQuery {
    pub cron: String,
}

#[derive(Serialize, ToSchema)]
pub struct CronPreview {
    pub schedule: String,
    /// The next five runs, server-local time.
    pub next: Vec<DateTime<FixedOffset>>,
}

/// Check a cron expression and list its next runs
#[utoipa::path(get, path = "/jobs/cron-preview", tag = "jobs", params(CronQuery), security(("bearer" = [])),
    responses((status = 200, body = CronPreview)))]
async fn preview_cron(Query(q): Query<CronQuery>) -> ApiResult<CronPreview> {
    let cron = jobs::parse_cron(&q.cron).map_err(|e| AppError::bad_request(format!("cron: {e}")))?;
    let mut next = Vec::new();
    let mut at = Utc::now();
    for _ in 0..5 {
        let t = jobs::next_run(&q.cron, at).map_err(AppError::bad_request)?;
        at = t.with_timezone(&Utc);
        next.push(t);
    }
    ok(CronPreview { schedule: cron.describe(), next })
}
