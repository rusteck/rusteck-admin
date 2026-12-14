//! Scheduled jobs: a registry of named handlers, and a scheduler that runs the jobs stored in
//! `sys_jobs` on their cron schedules.
//!
//! Several server instances may share a database: each due run is claimed with a conditional
//! update, so exactly one instance runs it.

mod builtin;

use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc, time::Duration};

use chrono::{DateTime, FixedOffset, Local, Utc};
use croner::{
    Cron,
    parser::{CronParser, Seconds},
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set, sea_query::Expr};
use serde_json::Value;

use crate::{
    entity::{job, job_log},
    state::AppState,
};

pub type JobResult = Pin<Box<dyn Future<Output = anyhow::Result<String>> + Send>>;

/// Code a job runs. Returns a one-line summary for the run log.
pub struct Handler {
    pub key: &'static str,
    pub description: &'static str,
    /// Example `args`, shown when creating a job.
    pub args_example: &'static str,
    pub run: fn(AppState, Value) -> JobResult,
}

/// Handlers by key: the built-in ones plus any a plugin adds.
#[derive(Default)]
pub struct Registry {
    handlers: BTreeMap<&'static str, Arc<Handler>>,
}

impl Registry {
    pub fn with_builtins() -> Self {
        let mut r = Self::default();
        for h in builtin::handlers() {
            r.add(h);
        }
        r
    }

    pub fn add(&mut self, handler: Handler) {
        self.handlers.insert(handler.key, Arc::new(handler));
    }

    pub fn get(&self, key: &str) -> Option<Arc<Handler>> {
        self.handlers.get(key).cloned()
    }

    pub fn all(&self) -> impl Iterator<Item = &Handler> {
        self.handlers.values().map(AsRef::as_ref)
    }
}

/// Longest a run may take before it is recorded as failed.
const RUN_TIMEOUT: Duration = Duration::from_secs(600);

pub fn parse_cron(expr: &str) -> Result<Cron, String> {
    CronParser::builder().seconds(Seconds::Optional).build().parse(expr.trim()).map_err(|e| e.to_string())
}

/// Next run after `after`. The schedule is read in server-local time; the result is in UTC, like
/// every stored timestamp (SQLite compares them as text, so offsets must match).
pub fn next_run(expr: &str, after: DateTime<Utc>) -> Result<DateTime<FixedOffset>, String> {
    let cron = parse_cron(expr)?;
    let local = after.with_timezone(&Local);
    cron.find_next_occurrence(&local, false).map(|t| t.with_timezone(&Utc).fixed_offset()).map_err(|e| e.to_string())
}

/// Runs `job` now and records the run. Never fails: errors end up in the log.
pub async fn run(state: &AppState, job: &job::Model, trigger: &str) -> Result<job_log::Model, sea_orm::DbErr> {
    let started = Utc::now();
    let clock = std::time::Instant::now();
    let outcome = match state.jobs.get(&job.handler) {
        None => Err(format!("unknown handler {}", job.handler)),
        Some(handler) => {
            let args: Value = serde_json::from_str(&job.args).unwrap_or(Value::Null);
            match tokio::time::timeout(RUN_TIMEOUT, (handler.run)(state.clone(), args)).await {
                Ok(Ok(summary)) => Ok(summary),
                Ok(Err(e)) => Err(format!("{e:#}")),
                Err(_) => Err(format!("timed out after {} s", RUN_TIMEOUT.as_secs())),
            }
        }
    };
    let (success, message) = match outcome {
        Ok(m) => (true, m),
        Err(m) => (false, m),
    };
    if !success {
        tracing::warn!(job = job.name, error = message, "job failed");
    }
    job::Entity::update_many()
        .col_expr(job::Column::LastRunAt, Expr::value(DateTime::<FixedOffset>::from(started)))
        .col_expr(job::Column::LastSuccess, Expr::value(success))
        .filter(job::Column::Id.eq(job.id))
        .exec(&state.db)
        .await?;
    job_log::ActiveModel {
        job_id: Set(job.id),
        trigger: Set(trigger.into()),
        success: Set(success),
        message: Set(message),
        duration_ms: Set(clock.elapsed().as_millis() as i64),
        started_at: Set(started.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await
}

/// Runs the jobs that are due, claiming each so that only one instance runs it.
pub async fn tick(state: &AppState) -> Result<(), sea_orm::DbErr> {
    let now = Utc::now();
    let due = job::Entity::find()
        .filter(job::Column::Enabled.eq(true))
        .filter(job::Column::NextRunAt.lte(DateTime::<FixedOffset>::from(now)))
        .all(&state.db)
        .await?;
    for job in due {
        let next = next_run(&job.cron, now).ok();
        let claimed = job::Entity::update_many()
            .col_expr(job::Column::NextRunAt, Expr::value(next))
            .filter(job::Column::Id.eq(job.id))
            .filter(job::Column::NextRunAt.eq(job.next_run_at))
            .exec(&state.db)
            .await?
            .rows_affected
            == 1;
        if claimed {
            let state = state.clone();
            tokio::spawn(async move {
                if let Err(e) = run(&state, &job, "schedule").await {
                    tracing::error!(job = job.name, error = %e, "could not record job run");
                }
            });
        }
    }
    Ok(())
}

/// Starts the scheduler loop (once per process).
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(e) = tick(&state).await {
                tracing::warn!(error = %e, "scheduler tick failed");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_with_and_without_seconds() {
        let now = Utc::now();
        assert!(next_run("*/5 * * * *", now).is_ok());
        let in_seconds = next_run("*/10 * * * * *", now).unwrap();
        assert!((in_seconds.with_timezone(&Utc) - now).num_seconds() <= 10);
        assert!(next_run("not a cron", now).is_err());
        assert!(next_run("61 * * * *", now).is_err());
    }
}
