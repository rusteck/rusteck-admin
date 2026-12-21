use std::collections::HashSet;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData};
use crate::{
    entity::{api, role_api},
    error::{ApiResult, AppError, ok, ok_empty},
    state::{AppState, RouteInfo},
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_apis, create_api, delete_apis))
        .routes(routes!(update_api, delete_api))
        .routes(routes!(api_groups))
        .routes(routes!(sync_apis))
}

const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];

#[derive(Serialize, ToSchema)]
pub struct ApiVo {
    pub id: i64,
    pub path: String,
    pub method: String,
    pub api_group: String,
    pub description: String,
    pub created_at: DateTime<FixedOffset>,
}

impl From<api::Model> for ApiVo {
    fn from(a: api::Model) -> Self {
        Self {
            id: a.id,
            path: a.path,
            method: a.method,
            api_group: a.api_group,
            description: a.description,
            created_at: a.created_at,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ApiQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches path or description.
    pub keyword: Option<String>,
    pub method: Option<String>,
    pub api_group: Option<String>,
}

/// List APIs
#[utoipa::path(get, path = "/apis", tag = "apis", params(ApiQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<ApiVo>)))]
async fn list_apis(State(state): State<AppState>, Query(q): Query<ApiQuery>) -> ApiResult<PageData<ApiVo>> {
    let page_query = super::PageQuery { page: q.page, page_size: q.page_size, keyword: q.keyword };
    let (page, page_size) = page_query.bounds();
    let mut query = api::Entity::find().order_by_asc(api::Column::ApiGroup).order_by_asc(api::Column::Path);
    if let Some(kw) = page_query.keyword() {
        query = query.filter(
            Condition::any().add(api::Column::Path.like(kw.clone())).add(api::Column::Description.like(kw.clone())),
        );
    }
    if let Some(m) = q.method.filter(|m| !m.is_empty()) {
        query = query.filter(api::Column::Method.eq(m.to_uppercase()));
    }
    if let Some(g) = q.api_group.filter(|g| !g.is_empty()) {
        query = query.filter(api::Column::ApiGroup.eq(g));
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let list = paginator.fetch_page(page - 1).await?.into_iter().map(ApiVo::from).collect();
    ok(PageData { list, total, page, page_size })
}

/// Distinct API groups
#[utoipa::path(get, path = "/apis/groups", tag = "apis", security(("bearer" = [])),
    responses((status = 200, body = Vec<String>)))]
async fn api_groups(State(state): State<AppState>) -> ApiResult<Vec<String>> {
    let groups: Vec<String> = api::Entity::find()
        .select_only()
        .column(api::Column::ApiGroup)
        .distinct()
        .order_by_asc(api::Column::ApiGroup)
        .into_tuple()
        .all(&state.db)
        .await?;
    ok(groups)
}

#[derive(Deserialize, ToSchema)]
pub struct ApiReq {
    pub path: String,
    pub method: String,
    pub api_group: String,
    pub description: String,
}

impl ApiReq {
    fn normalized(&self) -> Result<(String, String), AppError> {
        let method = self.method.trim().to_uppercase();
        if !METHODS.contains(&method.as_str()) {
            return Err(AppError::bad_request(format!("method must be one of {}", METHODS.join(", "))));
        }
        let path = self.path.trim().to_string();
        if !path.starts_with('/') {
            return Err(AppError::bad_request("path must start with /"));
        }
        Ok((path, method))
    }
}

async fn ensure_unique(state: &AppState, path: &str, method: &str, except: Option<i64>) -> Result<(), AppError> {
    let mut q = api::Entity::find().filter(api::Column::Path.eq(path)).filter(api::Column::Method.eq(method));
    if let Some(id) = except {
        q = q.filter(api::Column::Id.ne(id));
    }
    if q.count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("{method} {path} already exists")));
    }
    Ok(())
}

/// Create API
#[utoipa::path(post, path = "/apis", tag = "apis", request_body = ApiReq, security(("bearer" = [])))]
async fn create_api(State(state): State<AppState>, Json(req): Json<ApiReq>) -> ApiResult<i64> {
    let (path, method) = req.normalized()?;
    ensure_unique(&state, &path, &method, None).await?;
    let created = api::ActiveModel {
        path: Set(path),
        method: Set(method),
        api_group: Set(req.api_group.trim().into()),
        description: Set(req.description.trim().into()),
        created_at: Set(Utc::now().into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

/// Update API
#[utoipa::path(put, path = "/apis/{id}", tag = "apis", request_body = ApiReq, security(("bearer" = [])))]
async fn update_api(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<ApiReq>) -> ApiResult<()> {
    let a = api::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("api"))?;
    let (path, method) = req.normalized()?;
    ensure_unique(&state, &path, &method, Some(id)).await?;
    let mut am = a.into_active_model();
    am.path = Set(path);
    am.method = Set(method);
    am.api_group = Set(req.api_group.trim().into());
    am.description = Set(req.description.trim().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete API
#[utoipa::path(delete, path = "/apis/{id}", tag = "apis", security(("bearer" = [])))]
async fn delete_api(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    let txn = state.db.begin().await?;
    role_api::Entity::delete_many().filter(role_api::Column::ApiId.eq(id)).exec(&txn).await?;
    if api::Entity::delete_by_id(id).exec(&txn).await?.rows_affected == 0 {
        return Err(AppError::not_found("api"));
    }
    txn.commit().await?;
    ok_empty()
}

/// Delete APIs
#[utoipa::path(delete, path = "/apis", tag = "apis", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn delete_apis(State(state): State<AppState>, Json(body): Json<IdsBody>) -> ApiResult<u64> {
    if body.ids.is_empty() {
        return Err(AppError::bad_request("no ids given"));
    }
    let txn = state.db.begin().await?;
    role_api::Entity::delete_many().filter(role_api::Column::ApiId.is_in(body.ids.clone())).exec(&txn).await?;
    let res = api::Entity::delete_many().filter(api::Column::Id.is_in(body.ids)).exec(&txn).await?;
    txn.commit().await?;
    ok(res.rows_affected)
}

#[derive(Serialize, ToSchema)]
pub struct SyncResult {
    pub added: usize,
    pub total: usize,
}

/// Insert every protected route not yet in `sys_apis`. Returns how many were added.
pub async fn sync_routes<C: ConnectionTrait>(db: &C, routes: &[RouteInfo]) -> Result<usize, sea_orm::DbErr> {
    let existing: HashSet<(String, String)> =
        api::Entity::find().all(db).await?.into_iter().map(|a| (a.path, a.method)).collect();
    let now = Utc::now();
    let missing: Vec<api::ActiveModel> = routes
        .iter()
        .filter(|r| !existing.contains(&(r.path.clone(), r.method.clone())))
        .map(|r| api::ActiveModel {
            path: Set(r.path.clone()),
            method: Set(r.method.clone()),
            api_group: Set(r.group.clone()),
            description: Set(r.description.clone()),
            created_at: Set(now.into()),
            ..Default::default()
        })
        .collect();
    let added = missing.len();
    if added > 0 {
        api::Entity::insert_many(missing).exec(db).await?;
    }
    Ok(added)
}

/// Sync APIs from the server's routes
#[utoipa::path(post, path = "/apis/sync", tag = "apis", security(("bearer" = [])),
    responses((status = 200, body = SyncResult)))]
async fn sync_apis(State(state): State<AppState>) -> ApiResult<SyncResult> {
    let routes = state.protected_routes.get().map(Vec::as_slice).unwrap_or_default();
    let added = sync_routes(&state.db, routes).await?;
    ok(SyncResult { added, total: routes.len() })
}
