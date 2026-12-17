//! Example plugin: announcements. Shows every extension point: a table, protected and session
//! routes, menus with buttons, seed data and a job handler.

mod entity;

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DatabaseConnection, DatabaseTransaction, EntityTrait, IntoActiveModel,
    QueryFilter, QueryOrder, Set, sea_query::Expr,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub use self::entity::{Entity as Notice, Model as NoticeModel};
use super::Plugin;
use crate::{
    error::{ApiResult, AppError, ok, ok_empty},
    jobs::{Handler, JobResult},
    middleware::CurrentUser,
    seed::{Page, page},
    state::AppState,
};

pub struct NoticePlugin;

const LEVELS: [&str; 4] = ["info", "success", "warning", "danger"];

const PAGES: &[Page] = &[
    page("", "Plugins", "/plugins", None, "Puzzle", 40, &[]),
    page(
        "/plugins",
        "Notices",
        "/plugins/notice",
        Some("plugins/notice/index"),
        "Megaphone",
        1,
        &[("Create", "plugin:notice:create"), ("Edit", "plugin:notice:edit"), ("Delete", "plugin:notice:delete")],
    ),
];

#[sea_orm_migration::async_trait::async_trait]
impl Plugin for NoticePlugin {
    fn name(&self) -> &'static str {
        "notice"
    }

    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn description(&self) -> &'static str {
        "Announcements on the dashboard, with expiry."
    }

    async fn migrate(&self, db: &DatabaseConnection) -> anyhow::Result<()> {
        Ok(super::create_table(db, entity::Entity).await?)
    }

    fn pages(&self) -> &'static [Page] {
        PAGES
    }

    async fn seed(&self, txn: &DatabaseTransaction) -> anyhow::Result<()> {
        let now = Utc::now();
        entity::ActiveModel {
            title: Set("Welcome to rusteck".into()),
            content: Set("This notice comes from the example plugin in server/src/plugins/notice. Edit or delete it under Plugins → Notices.".into()),
            level: Set("info".into()),
            published: Set(true),
            expires_at: Set(None),
            created_by: Set(None),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(txn)
        .await?;
        Ok(())
    }

    fn routes(&self) -> OpenApiRouter<AppState> {
        OpenApiRouter::new().routes(routes!(list_notices, create_notice)).routes(routes!(update_notice, delete_notice))
    }

    fn session_routes(&self) -> OpenApiRouter<AppState> {
        OpenApiRouter::new().routes(routes!(active_notices))
    }

    fn jobs(&self) -> Vec<Handler> {
        vec![Handler {
            key: "notice_expire",
            description: "Unpublish notices whose expiry has passed.",
            args_example: "{}",
            run: |state: AppState, _| -> JobResult {
                Box::pin(async move {
                    let res = entity::Entity::update_many()
                        .col_expr(entity::Column::Published, Expr::value(false))
                        .filter(entity::Column::Published.eq(true))
                        .filter(entity::Column::ExpiresAt.lt(DateTime::<FixedOffset>::from(Utc::now())))
                        .exec(&state.db)
                        .await?;
                    Ok(format!("unpublished {} notices", res.rows_affected))
                })
            },
        }]
    }
}

#[derive(Serialize, ToSchema)]
pub struct NoticeVo {
    pub id: i64,
    pub title: String,
    pub content: String,
    pub level: String,
    pub published: bool,
    pub expires_at: Option<DateTime<FixedOffset>>,
    pub created_at: DateTime<FixedOffset>,
}

impl From<NoticeModel> for NoticeVo {
    fn from(n: NoticeModel) -> Self {
        Self {
            id: n.id,
            title: n.title,
            content: n.content,
            level: n.level,
            published: n.published,
            expires_at: n.expires_at,
            created_at: n.created_at,
        }
    }
}

/// List notices
#[utoipa::path(get, path = "/plugins/notice/notices", tag = "plugin: notice", security(("bearer" = [])),
    responses((status = 200, body = Vec<NoticeVo>)))]
async fn list_notices(State(state): State<AppState>) -> ApiResult<Vec<NoticeVo>> {
    let list = entity::Entity::find().order_by_desc(entity::Column::Id).all(&state.db).await?;
    ok(list.into_iter().map(NoticeVo::from).collect())
}

#[derive(Deserialize, ToSchema)]
pub struct NoticeReq {
    pub title: String,
    pub content: String,
    pub level: String,
    pub published: bool,
    pub expires_at: Option<DateTime<FixedOffset>>,
}

impl NoticeReq {
    fn validate(&self) -> Result<(), AppError> {
        if self.title.trim().is_empty() {
            return Err(AppError::bad_request("title is required"));
        }
        if !LEVELS.contains(&self.level.as_str()) {
            return Err(AppError::bad_request("level must be info, success, warning or danger"));
        }
        Ok(())
    }
}

/// Create notice
#[utoipa::path(post, path = "/plugins/notice/notices", tag = "plugin: notice", request_body = NoticeReq,
    security(("bearer" = [])))]
async fn create_notice(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(req): Json<NoticeReq>,
) -> ApiResult<i64> {
    req.validate()?;
    let now = Utc::now();
    let created = entity::ActiveModel {
        title: Set(req.title.trim().into()),
        content: Set(req.content),
        level: Set(req.level),
        published: Set(req.published),
        expires_at: Set(req.expires_at.map(|t| t.with_timezone(&Utc).fixed_offset())),
        created_by: Set(Some(current.id)),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

/// Update notice
#[utoipa::path(put, path = "/plugins/notice/notices/{id}", tag = "plugin: notice", request_body = NoticeReq,
    security(("bearer" = [])))]
async fn update_notice(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<NoticeReq>,
) -> ApiResult<()> {
    req.validate()?;
    let n = entity::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("notice"))?;
    let mut am = n.into_active_model();
    am.title = Set(req.title.trim().into());
    am.content = Set(req.content);
    am.level = Set(req.level);
    am.published = Set(req.published);
    am.expires_at = Set(req.expires_at.map(|t| t.with_timezone(&Utc).fixed_offset()));
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete notice
#[utoipa::path(delete, path = "/plugins/notice/notices/{id}", tag = "plugin: notice", security(("bearer" = [])))]
async fn delete_notice(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    if entity::Entity::delete_by_id(id).exec(&state.db).await?.rows_affected == 0 {
        return Err(AppError::not_found("notice"));
    }
    ok_empty()
}

/// Published, unexpired notices (for the dashboard)
#[utoipa::path(get, path = "/plugins/notice/active", tag = "plugin: notice", security(("bearer" = [])),
    responses((status = 200, body = Vec<NoticeVo>)))]
async fn active_notices(State(state): State<AppState>) -> ApiResult<Vec<NoticeVo>> {
    let now = DateTime::<FixedOffset>::from(Utc::now());
    let list = entity::Entity::find()
        .filter(entity::Column::Published.eq(true))
        .filter(Condition::any().add(entity::Column::ExpiresAt.is_null()).add(entity::Column::ExpiresAt.gt(now)))
        .order_by_desc(entity::Column::Id)
        .all(&state.db)
        .await?;
    ok(list.into_iter().map(NoticeVo::from).collect())
}
