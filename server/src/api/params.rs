use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder,
    Set,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{IdsBody, PageData, PageQuery, users::non_empty};
use crate::{
    entity::param,
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_params, create_param, delete_params)).routes(routes!(update_param))
}

/// No sign-in needed: settings the login page and shell show.
pub fn public_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(site))
}

#[derive(Serialize, ToSchema)]
pub struct ParamVo {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub value: String,
    pub description: Option<String>,
    pub public: bool,
    pub updated_at: DateTime<FixedOffset>,
}

impl From<param::Model> for ParamVo {
    fn from(p: param::Model) -> Self {
        Self {
            id: p.id,
            key: p.key,
            name: p.name,
            value: p.value,
            description: p.description,
            public: p.public,
            updated_at: p.updated_at,
        }
    }
}

/// List parameters
#[utoipa::path(get, path = "/params", tag = "params", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = PageData<ParamVo>)))]
async fn list_params(State(state): State<AppState>, Query(q): Query<PageQuery>) -> ApiResult<PageData<ParamVo>> {
    let (page, page_size) = q.bounds();
    let mut query = param::Entity::find().order_by_asc(param::Column::Key);
    if let Some(kw) = q.keyword() {
        query = query.filter(
            Condition::any().add(param::Column::Key.like(kw.clone())).add(param::Column::Name.like(kw.clone())),
        );
    }
    let paginator = query.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let list = paginator.fetch_page(page - 1).await?.into_iter().map(ParamVo::from).collect();
    ok(PageData { list, total, page, page_size })
}

/// Parameters the server owns, written only through their own checked paths: System Settings
/// (`PUT /system/config`, validated and applied at once; also bundle import) and the first-run
/// wizard. The parameter list shows them but can't create, edit, rename or delete them: an unchecked
/// `system.config` would apply only at the next start, and `system.initialized = false` would
/// reopen the setup wizard with the default passwords.
pub const RESERVED: &[&str] = &[super::sysconfig::KEY, super::setup::INITIALIZED];

fn reserved(key: &str) -> Result<(), AppError> {
    if RESERVED.contains(&key) {
        return Err(AppError::bad_request(format!(
            "parameter {key} is managed by the server (System Settings or setup), not the parameter list"
        )));
    }
    Ok(())
}

#[derive(Deserialize, ToSchema)]
pub struct ParamReq {
    pub key: String,
    pub name: String,
    pub value: String,
    pub description: Option<String>,
    pub public: bool,
}

impl ParamReq {
    async fn validate(&self, state: &AppState, self_id: Option<i64>) -> Result<String, AppError> {
        let key = self.key.trim().to_owned();
        if key.is_empty() || self.name.trim().is_empty() {
            return Err(AppError::bad_request("key and name are required"));
        }
        reserved(&key)?;
        let clash = param::Entity::find()
            .filter(param::Column::Key.eq(&key))
            .filter(param::Column::Id.ne(self_id.unwrap_or(0)))
            .count(&state.db)
            .await?;
        if clash > 0 {
            return Err(AppError::Conflict(format!("parameter {key} already exists")));
        }
        Ok(key)
    }
}

/// Create parameter
#[utoipa::path(post, path = "/params", tag = "params", request_body = ParamReq, security(("bearer" = [])))]
async fn create_param(State(state): State<AppState>, Json(req): Json<ParamReq>) -> ApiResult<i64> {
    let key = req.validate(&state, None).await?;
    let now = Utc::now();
    let created = param::ActiveModel {
        key: Set(key),
        name: Set(req.name.trim().into()),
        value: Set(req.value),
        description: Set(non_empty(req.description)),
        public: Set(req.public),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

/// Update parameter
#[utoipa::path(put, path = "/params/{id}", tag = "params", request_body = ParamReq, security(("bearer" = [])))]
async fn update_param(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<ParamReq>) -> ApiResult<()> {
    let p = param::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("parameter"))?;
    reserved(&p.key)?;
    let key = req.validate(&state, Some(id)).await?;
    let mut am = p.into_active_model();
    am.key = Set(key);
    am.name = Set(req.name.trim().into());
    am.value = Set(req.value);
    am.description = Set(non_empty(req.description));
    am.public = Set(req.public);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete parameters
#[utoipa::path(delete, path = "/params", tag = "params", request_body = IdsBody, security(("bearer" = [])),
    responses((status = 200, body = u64)))]
async fn delete_params(State(state): State<AppState>, Json(body): Json<IdsBody>) -> ApiResult<u64> {
    let doomed = param::Entity::find().filter(param::Column::Id.is_in(body.ids.clone())).all(&state.db).await?;
    for p in &doomed {
        reserved(&p.key)?;
    }
    let res = param::Entity::delete_many().filter(param::Column::Id.is_in(body.ids)).exec(&state.db).await?;
    ok(res.rows_affected)
}

/// Public parameters as `key → value`
#[utoipa::path(get, path = "/site", tag = "params", responses((status = 200, body = BTreeMap<String, String>)))]
async fn site(State(state): State<AppState>) -> ApiResult<BTreeMap<String, String>> {
    let list = param::Entity::find().filter(param::Column::Public.eq(true)).all(&state.db).await?;
    ok(list.into_iter().map(|p| (p.key, p.value)).collect())
}

/// A parameter's value, for server code (`None` when unset).
pub async fn get(db: &sea_orm::DatabaseConnection, key: &str) -> Result<Option<String>, sea_orm::DbErr> {
    Ok(param::Entity::find().filter(param::Column::Key.eq(key)).one(db).await?.map(|p| p.value))
}
