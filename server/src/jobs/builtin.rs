//! Housekeeping handlers that ship with the server.

use chrono::{Duration, Utc};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::Value;

use super::{Handler, JobResult};
use crate::{
    entity::{error_log, job_log, jwt_blacklist, login_log, notification, operation_log, queue_job},
    state::AppState,
};

fn keep_days(args: &Value, default: i64) -> anyhow::Result<i64> {
    match args.get("keep_days") {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            v.as_i64().filter(|d| *d >= 1).ok_or_else(|| anyhow::anyhow!("keep_days must be a whole number ≥ 1"))
        }
    }
}

pub fn handlers() -> Vec<Handler> {
    vec![
        Handler {
            key: "clean_revoked_tokens",
            description: "Delete signed-out tokens that have expired anyway.",
            args_example: "{}",
            run: |state: AppState, _| -> JobResult {
                Box::pin(async move {
                    let res = jwt_blacklist::Entity::delete_many()
                        .filter(jwt_blacklist::Column::ExpiresAt.lt(Utc::now()))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("removed {} expired tokens", res.rows_affected))
                })
            },
        },
        Handler {
            key: "clean_operation_logs",
            description: "Delete operation logs older than keep_days (default 90).",
            args_example: r#"{"keep_days": 90}"#,
            run: |state: AppState, args| -> JobResult {
                Box::pin(async move {
                    let days = keep_days(&args, 90)?;
                    let res = operation_log::Entity::delete_many()
                        .filter(operation_log::Column::CreatedAt.lt(Utc::now() - Duration::days(days)))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("removed {} logs older than {days} days", res.rows_affected))
                })
            },
        },
        Handler {
            key: "clean_login_logs",
            description: "Delete login logs older than keep_days (default 90).",
            args_example: r#"{"keep_days": 90}"#,
            run: |state: AppState, args| -> JobResult {
                Box::pin(async move {
                    let days = keep_days(&args, 90)?;
                    let res = login_log::Entity::delete_many()
                        .filter(login_log::Column::CreatedAt.lt(Utc::now() - Duration::days(days)))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("removed {} logs older than {days} days", res.rows_affected))
                })
            },
        },
        Handler {
            key: "clean_error_logs",
            description: "Delete resolved server errors older than keep_days (default 90).",
            args_example: r#"{"keep_days": 90}"#,
            run: |state: AppState, args| -> JobResult {
                Box::pin(async move {
                    let days = keep_days(&args, 90)?;
                    let res = error_log::Entity::delete_many()
                        .filter(error_log::Column::Resolved.eq(true))
                        .filter(error_log::Column::CreatedAt.lt(Utc::now() - Duration::days(days)))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("removed {} resolved errors older than {days} days", res.rows_affected))
                })
            },
        },
        Handler {
            key: "clean_job_logs",
            description: "Delete job run records older than keep_days (default 30).",
            args_example: r#"{"keep_days": 30}"#,
            run: |state: AppState, args| -> JobResult {
                Box::pin(async move {
                    let days = keep_days(&args, 30)?;
                    let res = job_log::Entity::delete_many()
                        .filter(job_log::Column::StartedAt.lt(Utc::now() - Duration::days(days)))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("removed {} runs older than {days} days", res.rows_affected))
                })
            },
        },
        Handler {
            key: "clean_queue_jobs",
            description: "Delete background tasks that succeeded more than keep_days ago (default 7).",
            args_example: r#"{"keep_days": 7}"#,
            run: |state: AppState, args| -> JobResult {
                Box::pin(async move {
                    let days = keep_days(&args, 7)?;
                    let res = queue_job::Entity::delete_many()
                        .filter(queue_job::Column::Status.eq(crate::queue::DONE))
                        .filter(queue_job::Column::FinishedAt.lt(Utc::now() - Duration::days(days)))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("removed {} tasks finished more than {days} days ago", res.rows_affected))
                })
            },
        },
        Handler {
            key: "clean_exports",
            description: "Delete background exports, files included, a day after they were asked for.",
            args_example: "{}",
            run: |state: AppState, _| -> JobResult {
                Box::pin(async move { Ok(format!("removed {} exports", crate::api::exports::sweep(&state).await?)) })
            },
        },
        Handler {
            key: "clean_notifications",
            description: "Delete read notifications older than keep_days (default 90).",
            args_example: r#"{"keep_days": 90}"#,
            run: |state: AppState, args| -> JobResult {
                Box::pin(async move {
                    let days = keep_days(&args, 90)?;
                    let res = notification::Entity::delete_many()
                        .filter(notification::Column::ReadAt.is_not_null())
                        .filter(notification::Column::CreatedAt.lt(Utc::now() - Duration::days(days)))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("removed {} notifications older than {days} days", res.rows_affected))
                })
            },
        },
    ]
}
