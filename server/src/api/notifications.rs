//! The notification centre: each user's own messages, a live stream of them, and sending one.

use std::{convert::Infallible, time::Duration};

use axum::{
    Json,
    extract::{Query, State},
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
};
use chrono::{DateTime, FixedOffset, Utc};
use futures::stream;
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, sea_query::Expr};
use serde::{Deserialize, Serialize};
use tokio::{sync::broadcast::error::RecvError, time::Instant};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery, users::non_empty};
use crate::{
    datascope,
    entity::{notification, user, user_role},
    error::{ApiResult, AppError, ok, ok_empty},
    middleware::CurrentUser,
    notify::{self, Level, Message},
    state::AppState,
};

/// A stream ends after this long and the page opens another, which checks the session again.
const STREAM_LIFE: Duration = Duration::from_secs(300);

pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list, remove)).routes(routes!(mark_read)).routes(routes!(stream_changes))
}

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(send))
}

#[derive(Serialize, ToSchema)]
pub struct NotificationVo {
    pub id: i64,
    /// `info`, `success`, `warning` or `error`.
    pub level: String,
    pub title: String,
    pub body: Option<String>,
    pub link: Option<String>,
    pub subject: Option<String>,
    pub sender: Option<String>,
    pub read: bool,
    pub created_at: DateTime<FixedOffset>,
}

impl From<notification::Model> for NotificationVo {
    fn from(n: notification::Model) -> Self {
        Self {
            id: n.id,
            level: n.level,
            title: n.title,
            body: n.body,
            link: n.link,
            subject: n.subject,
            sender: n.sender,
            read: n.read_at.is_some(),
            created_at: n.created_at,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NotificationQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Only unread ones.
    #[serde(default)]
    pub unread: bool,
}

/// My notifications, newest first
#[utoipa::path(get, path = "/notifications", tag = "notifications", params(NotificationQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<NotificationVo>)))]
async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<NotificationQuery>,
) -> ApiResult<PageData<NotificationVo>> {
    let (page, page_size) = PageQuery { page: q.page, page_size: q.page_size, keyword: None }.bounds();
    let mut query = notification::Entity::find().filter(notification::Column::UserId.eq(current.id));
    if q.unread {
        query = query.filter(notification::Column::ReadAt.is_null());
    }
    let pages = query.order_by_desc(notification::Column::Id).paginate(&state.db, page_size);
    let total = pages.num_items().await?;
    let list = pages.fetch_page(page - 1).await?.into_iter().map(Into::into).collect();
    ok(PageData { list, total, page, page_size })
}

#[derive(Deserialize, ToSchema)]
pub struct MarkReadReq {
    /// Leave out to mark every one.
    pub ids: Option<Vec<i64>>,
}

/// Mark my notifications read
#[utoipa::path(put, path = "/notifications/read", tag = "notifications", request_body = MarkReadReq, security(("bearer" = [])))]
async fn mark_read(State(state): State<AppState>, current: CurrentUser, Json(req): Json<MarkReadReq>) -> ApiResult<()> {
    let mut update = notification::Entity::update_many()
        .col_expr(notification::Column::ReadAt, Expr::value(DateTime::<FixedOffset>::from(Utc::now())))
        .filter(notification::Column::UserId.eq(current.id))
        .filter(notification::Column::ReadAt.is_null());
    if let Some(ids) = req.ids {
        update = update.filter(notification::Column::Id.is_in(ids));
    }
    update.exec(&state.db).await?;
    notify::changed(&state, &[current.id]);
    ok_empty()
}

/// Delete my notifications
#[utoipa::path(delete, path = "/notifications", tag = "notifications", request_body = IdsBody, security(("bearer" = [])))]
async fn remove(State(state): State<AppState>, current: CurrentUser, Json(req): Json<IdsBody>) -> ApiResult<()> {
    notification::Entity::delete_many()
        .filter(notification::Column::UserId.eq(current.id))
        .filter(notification::Column::Id.is_in(req.ids))
        .exec(&state.db)
        .await?;
    notify::changed(&state, &[current.id]);
    ok_empty()
}

#[derive(Serialize, ToSchema)]
pub struct Unread {
    pub unread: u64,
    /// The newest unread one.
    pub latest: Option<NotificationVo>,
}

async fn unread(state: &AppState, user_id: i64) -> Result<Unread, sea_orm::DbErr> {
    let mine = notification::Entity::find()
        .filter(notification::Column::UserId.eq(user_id))
        .filter(notification::Column::ReadAt.is_null());
    Ok(Unread {
        unread: mine.clone().count(&state.db).await?,
        latest: mine.order_by_desc(notification::Column::Id).one(&state.db).await?.map(Into::into),
    })
}

/// Server-sent events: what is unread, now and whenever it changes
///
/// Read it with `fetch` (an `EventSource` can't send the token) and reopen it when it ends.
#[utoipa::path(get, path = "/notifications/stream", tag = "notifications", security(("bearer" = [])),
    responses((status = 200, body = Unread, content_type = "text/event-stream")))]
async fn stream_changes(State(state): State<AppState>, current: CurrentUser) -> impl IntoResponse {
    let end = Instant::now() + STREAM_LIFE;
    // Subscribed before the first read, so nothing falls between the two.
    let changes = state.hub.subscribe();
    let events = stream::unfold((changes, true), move |(mut changes, first)| {
        let state = state.clone();
        async move {
            // The first event is the state now; each later one waits for a change.
            let mut waiting = !first;
            while waiting {
                match tokio::time::timeout_at(end, changes.recv()).await {
                    Ok(Ok(who)) => waiting = who.is_some_and(|id| id != current.id),
                    // Missed some: look anyway.
                    Ok(Err(RecvError::Lagged(_))) => waiting = false,
                    Ok(Err(RecvError::Closed)) | Err(_) => return None,
                }
            }
            let now = match unread(&state, current.id).await {
                Ok(u) => u,
                Err(e) => {
                    tracing::warn!(error = %e, "could not read notifications for a stream");
                    return None;
                }
            };
            let event = Event::default().event("unread").json_data(now).ok()?;
            Some((Ok::<_, Infallible>(event), (changes, false)))
        }
    });
    // Tells nginx not to hold events back.
    ([("x-accel-buffering", "no")], Sse::new(events).keep_alive(KeepAlive::new().interval(Duration::from_secs(20))))
}

#[derive(Deserialize, ToSchema)]
pub struct SendReq {
    pub title: String,
    pub body: Option<String>,
    /// Page of the admin it opens; starts with `/`.
    pub link: Option<String>,
    #[serde(default)]
    pub level: Level,
    #[serde(default)]
    pub user_ids: Vec<i64>,
    /// Everyone with one of these roles.
    #[serde(default)]
    pub role_ids: Vec<i64>,
    /// Everyone the sender can see.
    #[serde(default)]
    pub all: bool,
}

/// Send a notification; returns how many users got it
#[utoipa::path(post, path = "/notifications/send", tag = "notifications", request_body = SendReq, security(("bearer" = [])),
    responses((status = 200, body = usize)))]
async fn send(State(state): State<AppState>, current: CurrentUser, Json(req): Json<SendReq>) -> ApiResult<usize> {
    let title = req.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::bad_request("title is required, at most 200 characters"));
    }
    let link = non_empty(req.link);
    // Inside the admin only: `//host` would leave it.
    if link.as_deref().is_some_and(|l| !l.starts_with('/') || l.starts_with("//") || l.contains('\\') || l.len() > 250)
    {
        return Err(AppError::bad_request("link must be a page of this site, starting with /"));
    }
    let visible = datascope::visible_users(&state.db, &current).await?;
    let mut to = user::Entity::find().select_only().column(user::Column::Id).filter(user::Column::Enabled.eq(true));
    if !req.all {
        let mut ids = req.user_ids;
        if !req.role_ids.is_empty() {
            let holders =
                user_role::Entity::find().filter(user_role::Column::RoleId.is_in(req.role_ids)).all(&state.db).await?;
            ids.extend(holders.into_iter().map(|r| r.user_id));
        }
        to = to.filter(user::Column::Id.is_in(ids));
    }
    if let Some(visible) = visible {
        to = to.filter(user::Column::Id.is_in(visible));
    }
    let to: Vec<i64> = to.into_tuple().all(&state.db).await?;
    if to.is_empty() {
        return Err(AppError::bad_request("no one to send it to"));
    }
    let mut message = Message::new(title).level(req.level).sender(current.username.clone());
    if let Some(body) = non_empty(req.body) {
        message = message.body(body);
    }
    if let Some(link) = link {
        message = message.link(link);
    }
    notify::send(&state, &to, message).await?;
    ok(to.len())
}
