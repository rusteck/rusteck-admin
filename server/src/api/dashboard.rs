use axum::extract::{Query, State};
use chrono::{Days, Duration, FixedOffset, NaiveDate, TimeZone, Utc};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    api::logs::LogVo,
    entity::{api, menu, operation_log, role, user},
    error::{ApiResult, ok},
    middleware::auth::CurrentUser,
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(stats)).routes(routes!(activity))
}

#[derive(Serialize, ToSchema)]
pub struct Stats {
    pub users: u64,
    pub roles: u64,
    pub menus: u64,
    pub apis: u64,
    pub operation_logs: u64,
}

/// Dashboard counters
#[utoipa::path(get, path = "/dashboard/stats", tag = "dashboard", security(("bearer" = [])),
    responses((status = 200, body = Stats)))]
async fn stats(State(state): State<AppState>, current: CurrentUser) -> ApiResult<Stats> {
    let db = &state.db;
    // A tenant's users count their own tenant.
    if let Some(t) = crate::tenant::scope(&current) {
        let users: Vec<i64> = user::Entity::find()
            .filter(user::Column::TenantId.eq(t))
            .select_only()
            .column(user::Column::Id)
            .into_tuple()
            .all(db)
            .await?;
        return ok(Stats {
            users: users.len() as u64,
            roles: role::Entity::find().filter(role::Column::TenantId.eq(t)).count(db).await?,
            menus: menu::Entity::find().count(db).await?,
            apis: api::Entity::find().count(db).await?,
            operation_logs: operation_log::Entity::find()
                .filter(operation_log::Column::UserId.is_in(users))
                .count(db)
                .await?,
        });
    }
    ok(Stats {
        users: user::Entity::find().count(db).await?,
        roles: role::Entity::find().count(db).await?,
        menus: menu::Entity::find().count(db).await?,
        apis: api::Entity::find().count(db).await?,
        operation_logs: operation_log::Entity::find().count(db).await?,
    })
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ActivityQuery {
    /// Number of days, ending today (1–90, default 14).
    pub days: Option<u32>,
    /// The viewer's UTC offset in minutes east of UTC (e.g. 480 for UTC+8), so days split at their midnight.
    pub tz_offset: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct DayCount {
    /// `YYYY-MM-DD` in the viewer's time zone.
    pub date: NaiveDate,
    /// Operations that answered with a status below 400.
    pub success: u64,
    /// Operations that answered with 400 or above.
    pub error: u64,
}

#[derive(Serialize, ToSchema)]
pub struct Activity {
    pub days: Vec<DayCount>,
    /// The signed-in user's own latest operations.
    pub recent: Vec<LogVo>,
}

/// Write operations per day, and your own recent operations
#[utoipa::path(get, path = "/dashboard/activity", tag = "dashboard", params(ActivityQuery),
    security(("bearer" = [])), responses((status = 200, body = Activity)))]
async fn activity(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<ActivityQuery>,
) -> ApiResult<Activity> {
    let days = q.days.unwrap_or(14).clamp(1, 90);
    let tz = FixedOffset::east_opt(q.tz_offset.unwrap_or(0).clamp(-14 * 60, 14 * 60) * 60).expect("offset in range");
    let today = Utc::now().with_timezone(&tz).date_naive();
    let first = today - Days::new(u64::from(days - 1));
    let since = tz.from_local_datetime(&first.and_hms_opt(0, 0, 0).expect("midnight")).unwrap();

    // Bucketed in Rust so the query stays portable across Postgres, MySQL and SQLite.
    let mut query = operation_log::Entity::find()
        .select_only()
        .column(operation_log::Column::CreatedAt)
        .column(operation_log::Column::Status)
        .filter(operation_log::Column::CreatedAt.gte(since));
    if let Some(t) = crate::tenant::scope(&current) {
        let users: Vec<i64> = user::Entity::find()
            .filter(user::Column::TenantId.eq(t))
            .select_only()
            .column(user::Column::Id)
            .into_tuple()
            .all(&state.db)
            .await?;
        query = query.filter(operation_log::Column::UserId.is_in(users));
    }
    let rows: Vec<(chrono::DateTime<FixedOffset>, i32)> = query.into_tuple().all(&state.db).await?;
    let mut counts: Vec<DayCount> =
        (0..days).map(|i| DayCount { date: first + Duration::days(i64::from(i)), success: 0, error: 0 }).collect();
    for (at, status) in rows {
        let idx = (at.with_timezone(&tz).date_naive() - first).num_days();
        if let Some(day) = usize::try_from(idx).ok().and_then(|i| counts.get_mut(i)) {
            if status < 400 {
                day.success += 1;
            } else {
                day.error += 1;
            }
        }
    }

    let recent = operation_log::Entity::find()
        .filter(operation_log::Column::UserId.eq(current.id))
        .order_by_desc(operation_log::Column::Id)
        .limit(8)
        .all(&state.db)
        .await?
        .into_iter()
        .map(LogVo::from)
        .collect();
    ok(Activity { days: counts, recent })
}
