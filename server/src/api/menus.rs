use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, Set,
    TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    entity::{menu, role_menu},
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_menus, create_menu)).routes(routes!(update_menu, delete_menu))
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct MenuNode {
    pub id: i64,
    pub parent_id: i64,
    pub title: String,
    pub path: String,
    pub component: Option<String>,
    pub icon: Option<String>,
    pub sort: i32,
    pub hidden: bool,
    #[schema(no_recursion)]
    pub children: Vec<MenuNode>,
}

/// Arranges menus (already sorted) into a tree. Menus whose parent is missing become roots.
pub fn build_tree(menus: Vec<menu::Model>) -> Vec<MenuNode> {
    let ids: std::collections::HashSet<i64> = menus.iter().map(|m| m.id).collect();
    let mut by_parent: HashMap<i64, Vec<menu::Model>> = HashMap::new();
    for m in menus {
        let parent = if ids.contains(&m.parent_id) { m.parent_id } else { 0 };
        by_parent.entry(parent).or_default().push(m);
    }
    fn attach(parent: i64, by_parent: &mut HashMap<i64, Vec<menu::Model>>) -> Vec<MenuNode> {
        let Some(items) = by_parent.remove(&parent) else { return Vec::new() };
        items
            .into_iter()
            .map(|m| MenuNode {
                children: attach(m.id, by_parent),
                id: m.id,
                parent_id: m.parent_id,
                title: m.title,
                path: m.path,
                component: m.component,
                icon: m.icon,
                sort: m.sort,
                hidden: m.hidden,
            })
            .collect()
    }
    attach(0, &mut by_parent)
}

/// Full menu tree
#[utoipa::path(get, path = "/menus", tag = "menus", security(("bearer" = [])),
    responses((status = 200, body = Vec<MenuNode>)))]
async fn list_menus(State(state): State<AppState>) -> ApiResult<Vec<MenuNode>> {
    let all =
        menu::Entity::find().order_by_asc(menu::Column::Sort).order_by_asc(menu::Column::Id).all(&state.db).await?;
    ok(build_tree(all))
}

#[derive(Deserialize, ToSchema)]
pub struct MenuReq {
    pub parent_id: i64,
    pub title: String,
    pub path: String,
    pub component: Option<String>,
    pub icon: Option<String>,
    pub sort: i32,
    pub hidden: bool,
}

impl MenuReq {
    async fn validate(&self, state: &AppState, self_id: Option<i64>) -> Result<(), AppError> {
        if self.title.trim().is_empty() || !self.path.starts_with('/') {
            return Err(AppError::bad_request("title is required and path must start with /"));
        }
        if self.parent_id != 0 {
            // Walk up from the new parent; reaching self would create a cycle.
            let mut cur = self.parent_id;
            while cur != 0 {
                if Some(cur) == self_id {
                    return Err(AppError::bad_request("a menu cannot be moved under itself"));
                }
                cur = menu::Entity::find_by_id(cur)
                    .one(&state.db)
                    .await?
                    .ok_or_else(|| AppError::bad_request("parent menu does not exist"))?
                    .parent_id;
            }
        }
        Ok(())
    }
}

/// Create menu
#[utoipa::path(post, path = "/menus", tag = "menus", request_body = MenuReq, security(("bearer" = [])))]
async fn create_menu(State(state): State<AppState>, Json(req): Json<MenuReq>) -> ApiResult<i64> {
    req.validate(&state, None).await?;
    let now = Utc::now();
    let created = menu::ActiveModel {
        parent_id: Set(req.parent_id),
        title: Set(req.title.trim().into()),
        path: Set(req.path.trim().into()),
        component: Set(super::users::non_empty(req.component)),
        icon: Set(super::users::non_empty(req.icon)),
        sort: Set(req.sort),
        hidden: Set(req.hidden),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(created.id)
}

/// Update menu
#[utoipa::path(put, path = "/menus/{id}", tag = "menus", request_body = MenuReq, security(("bearer" = [])))]
async fn update_menu(State(state): State<AppState>, Path(id): Path<i64>, Json(req): Json<MenuReq>) -> ApiResult<()> {
    let m = menu::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("menu"))?;
    req.validate(&state, Some(id)).await?;
    let mut am = m.into_active_model();
    am.parent_id = Set(req.parent_id);
    am.title = Set(req.title.trim().into());
    am.path = Set(req.path.trim().into());
    am.component = Set(super::users::non_empty(req.component));
    am.icon = Set(super::users::non_empty(req.icon));
    am.sort = Set(req.sort);
    am.hidden = Set(req.hidden);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete menu
#[utoipa::path(delete, path = "/menus/{id}", tag = "menus", security(("bearer" = [])))]
async fn delete_menu(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    if menu::Entity::find().filter(menu::Column::ParentId.eq(id)).count(&state.db).await? > 0 {
        return Err(AppError::bad_request("delete the child menus first"));
    }
    let txn = state.db.begin().await?;
    role_menu::Entity::delete_many().filter(role_menu::Column::MenuId.eq(id)).exec(&txn).await?;
    if menu::Entity::delete_by_id(id).exec(&txn).await?.rows_affected == 0 {
        return Err(AppError::not_found("menu"));
    }
    txn.commit().await?;
    ok_empty()
}
