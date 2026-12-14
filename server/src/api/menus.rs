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
    /// Present on buttons only.
    pub permission: Option<String>,
    pub keep_alive: bool,
    pub link: Option<String>,
    pub embed: bool,
    pub query: Option<String>,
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
                permission: m.permission,
                keep_alive: m.keep_alive,
                link: m.link,
                embed: m.embed,
                query: m.query,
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
    /// Makes this a button: an action code such as `system:user:create`. Buttons need a parent page
    /// and ignore path, component and icon.
    #[serde(default)]
    pub permission: Option<String>,
    #[serde(default)]
    pub keep_alive: bool,
    /// An external `https://…` address or same-origin `/…` path to open instead of a page.
    #[serde(default)]
    pub link: Option<String>,
    /// With `link`: show it in a frame inside the app (at `path`) instead of a new browser tab.
    #[serde(default)]
    pub embed: bool,
    /// Query string added when opening the page, without `?`.
    #[serde(default)]
    pub query: Option<String>,
}

impl MenuReq {
    /// Trims the input and clears the fields a button does not use.
    fn normalize(mut self) -> Self {
        self.title = self.title.trim().into();
        self.path = self.path.trim().into();
        self.permission = super::users::non_empty(self.permission.map(|p| p.trim().to_owned()));
        self.link = super::users::non_empty(self.link.map(|l| l.trim().to_owned()));
        self.query = super::users::non_empty(self.query.map(|q| q.trim().trim_start_matches('?').to_owned()));
        if self.link.is_some() {
            // A link replaces the page; an embedded one still needs its own route.
            self.component = None;
        } else {
            self.embed = false;
        }
        if self.permission.is_some() {
            self.link = None;
            self.embed = false;
            self.query = None;
            self.keep_alive = false;
            self.path = String::new();
            self.component = None;
            self.icon = None;
            self.hidden = false;
        }
        self
    }

    async fn validate(&self, state: &AppState, self_id: Option<i64>) -> Result<(), AppError> {
        if self.title.is_empty() {
            return Err(AppError::bad_request("title is required"));
        }
        if let Some(link) = &self.link {
            let ok = link.starts_with("https://")
                || link.starts_with("http://")
                || (link.starts_with('/') && !link.starts_with("//"));
            if !ok {
                return Err(AppError::bad_request("link must start with https://, http:// or /"));
            }
            if self.embed && !self.path.starts_with('/') {
                return Err(AppError::bad_request("an embedded link needs a path such as /docs"));
            }
        }
        if let Some(code) = &self.permission {
            if self.parent_id == 0 {
                return Err(AppError::bad_request("a button must belong to a page"));
            }
            let taken = menu::Entity::find()
                .filter(menu::Column::Permission.eq(code.as_str()))
                .filter(menu::Column::Id.ne(self_id.unwrap_or(0)))
                .count(&state.db)
                .await?;
            if taken > 0 {
                return Err(AppError::Conflict(format!("permission code {code} already exists")));
            }
        } else if !self.path.starts_with('/') {
            return Err(AppError::bad_request("path must start with /"));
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
    let req = req.normalize();
    req.validate(&state, None).await?;
    let now = Utc::now();
    let created = menu::ActiveModel {
        parent_id: Set(req.parent_id),
        title: Set(req.title),
        path: Set(req.path),
        component: Set(super::users::non_empty(req.component)),
        icon: Set(super::users::non_empty(req.icon)),
        sort: Set(req.sort),
        hidden: Set(req.hidden),
        permission: Set(req.permission),
        keep_alive: Set(req.keep_alive),
        link: Set(req.link),
        embed: Set(req.embed),
        query: Set(req.query),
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
    let req = req.normalize();
    req.validate(&state, Some(id)).await?;
    let mut am = m.into_active_model();
    am.parent_id = Set(req.parent_id);
    am.title = Set(req.title);
    am.path = Set(req.path);
    am.component = Set(super::users::non_empty(req.component));
    am.icon = Set(super::users::non_empty(req.icon));
    am.sort = Set(req.sort);
    am.hidden = Set(req.hidden);
    am.permission = Set(req.permission);
    am.keep_alive = Set(req.keep_alive);
    am.link = Set(req.link);
    am.embed = Set(req.embed);
    am.query = Set(req.query);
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
