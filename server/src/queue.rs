//! Background tasks: work a request hands over instead of making the caller wait, kept in
//! `sys_queue_jobs` so it survives restarts and is retried when it fails.
//!
//! ```ignore
//! queue::Push::new("send_mail", &json!({"to": to, "subject": s, "body": b})).dispatch(&state).await?;
//! ```
//!
//! The database is the queue, so a job can be added in the same transaction as the change it
//! belongs to ([`Push::insert`]). Every instance runs workers; a job is claimed with a conditional
//! update, so one worker gets it. A worker renews its lease while it runs, and a job whose lease
//! lapsed (its server died) is taken over. A task may therefore run more than once: make it safe
//! to repeat.
//!
//! Scheduled work is [`crate::jobs`]; it may push tasks here.

mod builtin;

use std::{collections::BTreeMap, future::Future, panic::AssertUnwindSafe, pin::Pin, sync::Arc, time::Duration};

use chrono::{DateTime, FixedOffset, SubsecRound, Utc};
use futures::FutureExt;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, DbErr, EntityTrait, QueryFilter, QueryOrder,
    QuerySelect, Set, sea_query::Expr,
};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::{Notify, Semaphore};

use crate::{entity::queue_job, state::AppState};

pub const PENDING: &str = "pending";
pub const RUNNING: &str = "running";
pub const DONE: &str = "done";
pub const FAILED: &str = "failed";

/// A job is taken over when its worker has not renewed it for this long.
const LEASE: Duration = Duration::from_secs(60);
const RENEW_EVERY: Duration = Duration::from_secs(20);
/// How often an idle worker looks for jobs another instance added, or that are due for a retry.
const POLL: Duration = Duration::from_secs(1);

pub type TaskResult = Pin<Box<dyn Future<Output = anyhow::Result<String>> + Send>>;

pub type OnFailed = fn(AppState, Value, String) -> Pin<Box<dyn Future<Output = ()> + Send>>;

/// The run a task is in.
#[derive(Clone, Debug)]
pub struct Run {
    pub job_id: i64,
    /// 1 for the first try.
    pub attempt: i32,
    pub user_id: Option<i64>,
}

/// Code a job runs. Returns a one-line summary; an error is retried unless it is [`Permanent`].
#[derive(Clone)]
pub struct Task {
    pub key: &'static str,
    pub description: &'static str,
    /// Tries in all, the first included.
    pub max_attempts: i32,
    pub timeout: Duration,
    pub run: fn(AppState, Run, Value) -> TaskResult,
    /// Called once when the job is given up, with the last error.
    pub on_failed: Option<OnFailed>,
}

/// Tasks by key: the built-in ones plus any a plugin adds.
#[derive(Default)]
pub struct Queue {
    tasks: BTreeMap<&'static str, Task>,
    wake: Notify,
}

impl Queue {
    pub fn with_builtins() -> Self {
        let mut q = Self::default();
        for t in builtin::tasks() {
            q.add(t);
        }
        q
    }

    pub fn add(&mut self, task: Task) {
        self.tasks.insert(task.key, task);
    }

    pub fn get(&self, key: &str) -> Option<&Task> {
        self.tasks.get(key)
    }

    pub fn all(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values()
    }

    /// Makes an idle worker of this instance look now rather than at its next poll.
    pub fn wake(&self) {
        self.wake.notify_one();
    }
}

/// An error trying again won't fix: the job fails at once.
#[derive(Debug)]
pub struct Permanent(pub String);

impl std::fmt::Display for Permanent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Permanent {}

/// A job to add.
#[derive(Clone, Debug)]
pub struct Push {
    task: &'static str,
    payload: String,
    user_id: Option<i64>,
    delay: Duration,
    sensitive: bool,
    priority: i32,
}

impl Push {
    pub fn new(task: &'static str, payload: &impl Serialize) -> Self {
        Self {
            task,
            payload: serde_json::to_string(payload).expect("a payload is plain data"),
            user_id: None,
            delay: Duration::ZERO,
            sensitive: false,
            priority: 0,
        }
    }

    pub fn by(mut self, user_id: i64) -> Self {
        self.user_id = Some(user_id);
        self
    }

    pub fn after(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The payload holds a secret: the queue page never shows it, and it is erased when the job ends.
    pub fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }

    /// Higher runs first among jobs that are due.
    pub fn priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    /// Adds the job on `db`, which may be a transaction: the job then exists only if it commits.
    /// Workers find it at their next poll; call [`Queue::wake`] after the commit to save the wait.
    pub async fn insert(self, state: &AppState, db: &impl ConnectionTrait) -> anyhow::Result<i64> {
        let task = state.queue.get(self.task).ok_or_else(|| anyhow::anyhow!("unknown task {}", self.task))?;
        let now = Utc::now();
        let job = queue_job::ActiveModel {
            task: Set(self.task.into()),
            payload: Set(self.payload),
            sensitive: Set(self.sensitive),
            status: Set(PENDING.into()),
            attempts: Set(0),
            max_attempts: Set(task.max_attempts),
            priority: Set(self.priority),
            // MySQL rounds to whole seconds, possibly up: that would hold the job back.
            run_at: Set((now + self.delay).trunc_subsecs(0).into()),
            user_id: Set(self.user_id),
            created_at: Set(now.into()),
            ..Default::default()
        }
        .insert(db)
        .await?;
        Ok(job.id)
    }

    /// Adds the job and wakes a worker.
    pub async fn dispatch(self, state: &AppState) -> anyhow::Result<i64> {
        let id = self.insert(state, &state.db).await?;
        state.queue.wake();
        Ok(id)
    }
}

/// Wait before try `attempt + 1`: 10 s, 30 s, 90 s… at most an hour.
fn backoff(attempt: i32) -> Duration {
    let exponent = u32::try_from(attempt - 1).unwrap_or(0).min(10);
    Duration::from_secs((10 * 3u64.pow(exponent)).min(3600))
}

fn utc(t: DateTime<Utc>) -> DateTime<FixedOffset> {
    t.into()
}

/// Takes the next job that is due, or one whose worker died.
async fn claim(state: &AppState) -> Result<Option<queue_job::Model>, DbErr> {
    // Only here: elsewhere its `min` clashes with the one of numbers.
    use sea_orm::ExprTrait;
    let now = Utc::now();
    let due = queue_job::Entity::find()
        .filter(
            Condition::any()
                .add(queue_job::Column::Status.eq(PENDING).and(queue_job::Column::RunAt.lte(utc(now))))
                .add(queue_job::Column::Status.eq(RUNNING).and(queue_job::Column::LeaseUntil.lt(utc(now)))),
        )
        .order_by_desc(queue_job::Column::Priority)
        .order_by_asc(queue_job::Column::RunAt)
        .order_by_asc(queue_job::Column::Id)
        .limit(10)
        .all(&state.db)
        .await?;
    for mut job in due {
        // Its last try was cut short: there is none left to take over with.
        if job.status == RUNNING && job.attempts >= job.max_attempts {
            give_up(state, &job, "the server running it stopped".into()).await?;
            continue;
        }
        let claimed = queue_job::Entity::update_many()
            .col_expr(queue_job::Column::Status, Expr::value(RUNNING))
            .col_expr(queue_job::Column::Attempts, Expr::value(job.attempts + 1))
            .col_expr(queue_job::Column::StartedAt, Expr::value(utc(now)))
            .col_expr(queue_job::Column::LeaseUntil, Expr::value(utc(now + LEASE)))
            .filter(queue_job::Column::Id.eq(job.id))
            .filter(queue_job::Column::Status.eq(job.status.clone()))
            .filter(queue_job::Column::Attempts.eq(job.attempts))
            .exec(&state.db)
            .await?
            .rows_affected
            == 1;
        if claimed {
            job.attempts += 1;
            return Ok(Some(job));
        }
    }
    Ok(None)
}

/// The job, as long as this run still holds it.
fn held(job: &queue_job::Model) -> Condition {
    Condition::all()
        .add(queue_job::Column::Id.eq(job.id))
        .add(queue_job::Column::Status.eq(RUNNING))
        .add(queue_job::Column::Attempts.eq(job.attempts))
}

async fn finish(state: &AppState, job: &queue_job::Model, status: &str, message: &str) -> Result<bool, DbErr> {
    let mut update = queue_job::Entity::update_many()
        .col_expr(queue_job::Column::Status, Expr::value(status))
        .col_expr(queue_job::Column::Message, Expr::value(message))
        .col_expr(queue_job::Column::FinishedAt, Expr::value(utc(Utc::now())))
        .col_expr(queue_job::Column::LeaseUntil, Expr::value(None::<DateTime<FixedOffset>>));
    if job.sensitive {
        update = update.col_expr(queue_job::Column::Payload, Expr::value("{}"));
    }
    Ok(update.filter(held(job)).exec(&state.db).await?.rows_affected == 1)
}

async fn give_up(state: &AppState, job: &queue_job::Model, error: String) -> Result<(), DbErr> {
    if !finish(state, job, FAILED, &error).await? {
        return Ok(());
    }
    tracing::warn!(job = job.id, task = job.task, error, "background task failed");
    if let Some(on_failed) = state.queue.get(&job.task).and_then(|t| t.on_failed) {
        let payload = serde_json::from_str(&job.payload).unwrap_or(Value::Null);
        on_failed(state.clone(), payload, error).await;
    }
    Ok(())
}

/// Runs a claimed job and records how it ended.
async fn run(state: &AppState, job: queue_job::Model) -> Result<(), DbErr> {
    let Some(task) = state.queue.get(&job.task) else {
        return give_up(state, &job, format!("unknown task {}", job.task)).await;
    };
    let payload: Value = serde_json::from_str(&job.payload).unwrap_or(Value::Null);
    let this = Run { job_id: job.id, attempt: job.attempts, user_id: job.user_id };
    // Started inside the guarded future, so a panic before its first await is caught as well.
    let (body, for_body) = (task.run, state.clone());
    let work = AssertUnwindSafe(async move { body(for_body, this, payload).await }).catch_unwind();
    let work = tokio::time::timeout(task.timeout, work);
    tokio::pin!(work);
    let mut renew = tokio::time::interval(RENEW_EVERY);
    renew.tick().await;
    let outcome = loop {
        tokio::select! {
            done = &mut work => break done,
            _ = renew.tick() => {
                let kept = queue_job::Entity::update_many()
                    .col_expr(queue_job::Column::LeaseUntil, Expr::value(utc(Utc::now() + LEASE)))
                    .filter(held(&job))
                    .exec(&state.db)
                    .await;
                match kept {
                    // Another worker has it now: stop, and leave the record to them.
                    Ok(r) if r.rows_affected == 0 => {
                        tracing::warn!(job = job.id, task = job.task, "lost a background task to another worker");
                        return Ok(());
                    }
                    Ok(_) => {}
                    Err(e) => tracing::warn!(job = job.id, error = %e, "could not renew a background task"),
                }
            }
        }
    };
    let (error, permanent) = match outcome {
        Ok(Ok(Ok(summary))) => return finish(state, &job, DONE, &summary).await.map(|_| ()),
        Ok(Ok(Err(e))) => (format!("{e:#}"), e.downcast_ref::<Permanent>().is_some()),
        Ok(Err(panic)) => {
            let text = panic
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            (format!("panicked: {text}"), false)
        }
        Err(_) => (format!("timed out after {} s", task.timeout.as_secs()), false),
    };
    if permanent || job.attempts >= job.max_attempts {
        return give_up(state, &job, error).await;
    }
    queue_job::Entity::update_many()
        .col_expr(queue_job::Column::Status, Expr::value(PENDING))
        .col_expr(queue_job::Column::Message, Expr::value(error))
        .col_expr(queue_job::Column::RunAt, Expr::value(utc(Utc::now() + backoff(job.attempts))))
        .col_expr(queue_job::Column::LeaseUntil, Expr::value(None::<DateTime<FixedOffset>>))
        .filter(held(&job))
        .exec(&state.db)
        .await?;
    Ok(())
}

/// Starts this instance's workers: at most `workers` tasks at a time.
pub fn spawn(state: AppState, workers: usize) {
    if workers == 0 {
        return;
    }
    tokio::spawn(async move {
        let slots = Arc::new(Semaphore::new(workers));
        loop {
            let slot = slots.clone().acquire_owned().await.expect("never closed");
            match claim(&state).await {
                Ok(Some(job)) => {
                    let state = state.clone();
                    tokio::spawn(async move {
                        let _slot = slot;
                        let id = job.id;
                        if let Err(e) = run(&state, job).await {
                            // Its lease lapses, and it is taken over.
                            tracing::error!(job = id, error = %e, "could not record a background task");
                        }
                    });
                }
                Ok(None) => {
                    drop(slot);
                    tokio::select! {
                        () = tokio::time::sleep(POLL) => {}
                        () = state.queue.wake.notified() => {}
                    }
                }
                Err(e) => {
                    drop(slot);
                    tracing::warn!(error = %e, "could not read the task queue");
                    tokio::time::sleep(POLL * 5).await;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_is_capped() {
        let waits: Vec<u64> = [1, 2, 3, 20].map(|n| backoff(n).as_secs()).into();
        assert_eq!(waits, [10, 30, 90, 3600]);
    }
}
