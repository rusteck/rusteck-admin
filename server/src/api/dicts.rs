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
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{PageQuery, users::non_empty};
use crate::{
    entity::{dict, dict_item},
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_dicts, create_dict))
        .routes(routes!(update_dict, delete_dict))
        .routes(routes!(list_items, create_item))
        .routes(routes!(update_item, delete_item))
}

/// For any signed-in user: what pages need to render selects and tags.
pub fn session_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(dict_options))
}

#[derive(Serialize, ToSchema)]
pub struct DictVo {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    pub enabled: bool,
    pub item_count: u64,
    pub created_at: DateTime<FixedOffset>,
}

/// List dictionaries
#[utoipa::path(get, path = "/dicts", tag = "dicts", params(PageQuery), security(("bearer" = [])),
    responses((status = 200, body = Vec<DictVo>)))]
async fn list_dicts(State(state): State<AppState>, Query(q): Query<PageQuery>) -> ApiResult<Vec<DictVo>> {
    let mut query = dict::Entity::find().order_by_asc(dict::Column::Id);
    if let Some(kw) = q.keyword() {
        query = query
            .filter(Condition::any().add(dict::Column::Name.like(kw.clone())).add(dict::Column::Code.like(kw.clone())));
    }
    let mut list = Vec::new();
    for d in query.all(&state.db).await? {
        let item_count = dict_item::Entity::find().filter(dict_item::Column::DictId.eq(d.id)).count(&state.db).await?;
        list.push(DictVo {
            id: d.id,
            name: d.name,
            code: d.code,
            description: d.description,
            enabled: d.enabled,
            item_count,
            created_at: d.created_at,
        });
    }
    ok(list)
}

#[derive(Deserialize, ToSchema)]
pub struct DictReq {
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    pub enabled: bool,
}

impl DictReq {
    async fn validate(&self, state: &AppState, self_id: Option<i64>) -> Result<(String, String), AppError> {
        let (name, code) = (self.name.trim().to_owned(), self.code.trim().to_owned());
        if name.is_empty() || code.is_empty() {
            return Err(AppError::bad_request("name and code are required"));
        }
        let clash = dict::Entity::find()
            .filter(dict::Column::Code.eq(&code))
            .filter(dict::Column::Id.ne(self_id.unwrap_or(0)))
            .count(&state.db)
            .await?;
        if clash > 0 {
            return Err(AppError::Conflict(format!("dictionary code {code} already exists")));
        }
        Ok((name, code))
    }
}

/// Create dictionary
#[utoipa::path(post, path = "/dicts", tag = "dicts", request_body = DictReq, security(("bearer" = [])))]
async fn create_dict(State(state): State<AppState>, Json(req): Json<DictReq>) -> ApiResult<i64> {
    let (name, code) = req.validate(&state, None).await?;
    let now = Utc::now();
    let created = dict::ActiveModel {
        name: Set(name),
        code: Set(code),
        description: Set(non_empty(req.description)),
        enabled: Set(req.enabled),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

/// Update dictionary
#[utoipa::path(put, path = "/dicts/{id}", tag = "dicts", request_body = DictReq, security(("bearer" = [])))]
async fn update_dict(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<DictReq>) -> ApiResult<()> {
    let d = dict::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("dictionary"))?;
    let (name, code) = req.validate(&state, Some(id)).await?;
    let mut am = d.into_active_model();
    am.name = Set(name);
    am.code = Set(code);
    am.description = Set(non_empty(req.description));
    am.enabled = Set(req.enabled);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete dictionary and its items
#[utoipa::path(delete, path = "/dicts/{id}", tag = "dicts", security(("bearer" = [])))]
async fn delete_dict(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    let txn = state.db.begin().await?;
    dict_item::Entity::delete_many().filter(dict_item::Column::DictId.eq(id)).exec(&txn).await?;
    if dict::Entity::delete_by_id(id).exec(&txn).await?.rows_affected == 0 {
        return Err(AppError::not_found("dictionary"));
    }
    txn.commit().await?;
    ok_empty()
}

#[derive(Serialize, ToSchema)]
pub struct ItemVo {
    pub id: i64,
    pub dict_id: i64,
    pub label: String,
    pub value: String,
    pub color: Option<String>,
    pub sort: i32,
    pub enabled: bool,
}

impl From<dict_item::Model> for ItemVo {
    fn from(i: dict_item::Model) -> Self {
        Self {
            id: i.id,
            dict_id: i.dict_id,
            label: i.label,
            value: i.value,
            color: i.color,
            sort: i.sort,
            enabled: i.enabled,
        }
    }
}

/// Items of a dictionary
#[utoipa::path(get, path = "/dicts/{id}/items", tag = "dicts", security(("bearer" = [])),
    responses((status = 200, body = Vec<ItemVo>)))]
async fn list_items(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Vec<ItemVo>> {
    let items = dict_item::Entity::find()
        .filter(dict_item::Column::DictId.eq(id))
        .order_by_asc(dict_item::Column::Sort)
        .order_by_asc(dict_item::Column::Id)
        .all(&state.db)
        .await?;
    ok(items.into_iter().map(ItemVo::from).collect())
}

#[derive(Deserialize, ToSchema)]
pub struct ItemReq {
    pub label: String,
    pub value: String,
    pub color: Option<String>,
    pub sort: i32,
    pub enabled: bool,
}

async fn check_item(state: &AppState, dict_id: i64, req: &ItemReq, self_id: Option<i64>) -> Result<(), AppError> {
    if req.label.trim().is_empty() || req.value.trim().is_empty() {
        return Err(AppError::bad_request("label and value are required"));
    }
    let clash = dict_item::Entity::find()
        .filter(dict_item::Column::DictId.eq(dict_id))
        .filter(dict_item::Column::Value.eq(req.value.trim()))
        .filter(dict_item::Column::Id.ne(self_id.unwrap_or(0)))
        .count(&state.db)
        .await?;
    if clash > 0 {
        return Err(AppError::Conflict(format!("value {} already exists in this dictionary", req.value.trim())));
    }
    Ok(())
}

/// Add an item
#[utoipa::path(post, path = "/dicts/{id}/items", tag = "dicts", request_body = ItemReq, security(("bearer" = [])))]
async fn create_item(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<ItemReq>) -> ApiResult<i64> {
    dict::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("dictionary"))?;
    check_item(&state, id, &req, None).await?;
    let now = Utc::now();
    let created = dict_item::ActiveModel {
        dict_id: Set(id),
        label: Set(req.label.trim().into()),
        value: Set(req.value.trim().into()),
        color: Set(non_empty(req.color)),
        sort: Set(req.sort),
        enabled: Set(req.enabled),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

/// Update an item
#[utoipa::path(put, path = "/dict-items/{id}", tag = "dicts", request_body = ItemReq, security(("bearer" = [])))]
async fn update_item(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<ItemReq>) -> ApiResult<()> {
    let item = dict_item::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("item"))?;
    check_item(&state, item.dict_id, &req, Some(id)).await?;
    let mut am = item.into_active_model();
    am.label = Set(req.label.trim().into());
    am.value = Set(req.value.trim().into());
    am.color = Set(non_empty(req.color));
    am.sort = Set(req.sort);
    am.enabled = Set(req.enabled);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete an item
#[utoipa::path(delete, path = "/dict-items/{id}", tag = "dicts", security(("bearer" = [])))]
async fn delete_item(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    if dict_item::Entity::delete_by_id(id).exec(&state.db).await?.rows_affected == 0 {
        return Err(AppError::not_found("item"));
    }
    ok_empty()
}

#[derive(Serialize, ToSchema)]
pub struct DictOption {
    pub label: String,
    pub value: String,
    pub color: Option<String>,
}

/// Enabled options of an enabled dictionary, by code
#[utoipa::path(get, path = "/dict-options/{code}", tag = "dicts", security(("bearer" = [])),
    responses((status = 200, body = Vec<DictOption>)))]
async fn dict_options(State(state): State<AppState>, Path(code): Path<String>) -> ApiResult<Vec<DictOption>> {
    let Some(d) = dict::Entity::find()
        .filter(dict::Column::Code.eq(&code))
        .filter(dict::Column::Enabled.eq(true))
        .one(&state.db)
        .await?
    else {
        return ok(Vec::new());
    };
    let items = dict_item::Entity::find()
        .filter(dict_item::Column::DictId.eq(d.id))
        .filter(dict_item::Column::Enabled.eq(true))
        .order_by_asc(dict_item::Column::Sort)
        .order_by_asc(dict_item::Column::Id)
        .all(&state.db)
        .await?;
    ok(items.into_iter().map(|i| DictOption { label: i.label, value: i.value, color: i.color }).collect())
}
