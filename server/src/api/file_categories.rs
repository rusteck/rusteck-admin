//! Categories of the media library: a tree of folders for files.

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, QuerySelect, Set, TransactionTrait,
    sea_query::Expr,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    entity::{file, file_category},
    error::{ApiResult, AppError, ok, ok_empty},
    state::AppState,
};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_categories, create_category))
        .routes(routes!(update_category, delete_category))
}

/// Categories nest at most this deep.
const MAX_DEPTH: usize = 5;

/// `id` and every category under it.
pub fn subtree(all: &[file_category::Model], id: i64) -> Vec<i64> {
    let mut out = vec![id];
    let mut i = 0;
    while i < out.len() {
        let parent = out[i];
        out.extend(all.iter().filter(|c| c.parent_id == Some(parent)).map(|c| c.id));
        i += 1;
    }
    out
}

/// How many levels `id` is from the top (1 for a top-level category).
fn depth(all: &[file_category::Model], id: i64) -> usize {
    let mut depth = 0;
    let mut at = Some(id);
    while let Some(id) = at {
        depth += 1;
        at = all.iter().find(|c| c.id == id).and_then(|c| c.parent_id);
        if depth > all.len() {
            break;
        }
    }
    depth
}

/// Rejects a category id that doesn't exist (`None` is always fine).
pub async fn ensure_exists(state: &AppState, id: Option<i64>) -> Result<(), AppError> {
    if let Some(id) = id
        && file_category::Entity::find_by_id(id).one(&state.db).await?.is_none()
    {
        return Err(AppError::bad_request("no such category"));
    }
    Ok(())
}

#[derive(Serialize, ToSchema)]
pub struct CategoryVo {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub sort: i32,
    /// Files directly in it.
    pub files: u64,
}

#[derive(Serialize, ToSchema)]
pub struct CategoryList {
    /// Every category, flat; the client builds the tree from `parent_id`.
    pub list: Vec<CategoryVo>,
    /// Files in no category.
    pub uncategorised: u64,
}

/// List media categories
#[utoipa::path(get, path = "/file-categories", tag = "files", security(("bearer" = [])),
    responses((status = 200, body = CategoryList)))]
async fn list_categories(State(state): State<AppState>) -> ApiResult<CategoryList> {
    let all = file_category::Entity::find().all(&state.db).await?;
    let counts: Vec<(Option<i64>, i64)> = file::Entity::find()
        .select_only()
        .column(file::Column::CategoryId)
        .column_as(file::Column::Id.count(), "n")
        .group_by(file::Column::CategoryId)
        .into_tuple()
        .all(&state.db)
        .await?;
    let count_of = |id: Option<i64>| counts.iter().find(|(c, _)| *c == id).map_or(0, |(_, n)| *n as u64);
    let mut list: Vec<CategoryVo> = all
        .into_iter()
        .map(|c| CategoryVo {
            files: count_of(Some(c.id)),
            id: c.id,
            parent_id: c.parent_id,
            name: c.name,
            sort: c.sort,
        })
        .collect();
    list.sort_by(|a, b| a.sort.cmp(&b.sort).then(a.id.cmp(&b.id)));
    ok(CategoryList { list, uncategorised: count_of(None) })
}

#[derive(Deserialize, ToSchema)]
pub struct CategoryReq {
    pub name: String,
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub sort: i32,
}

fn checked_name(name: &str) -> Result<String, AppError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 50 {
        return Err(AppError::bad_request("name must be 1–50 characters"));
    }
    Ok(name.to_owned())
}

/// Create a media category
#[utoipa::path(post, path = "/file-categories", tag = "files", request_body = CategoryReq, security(("bearer" = [])),
    responses((status = 200, body = i64)))]
async fn create_category(State(state): State<AppState>, Json(req): Json<CategoryReq>) -> ApiResult<i64> {
    let name = checked_name(&req.name)?;
    let all = file_category::Entity::find().all(&state.db).await?;
    if let Some(parent) = req.parent_id {
        if !all.iter().any(|c| c.id == parent) {
            return Err(AppError::bad_request("no such parent category"));
        }
        if depth(&all, parent) >= MAX_DEPTH {
            return Err(AppError::bad_request(format!("categories nest at most {MAX_DEPTH} deep")));
        }
    }
    let saved = file_category::ActiveModel {
        parent_id: Set(req.parent_id),
        name: Set(name),
        sort: Set(req.sort),
        created_at: Set(Utc::now().into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    ok(saved.id)
}

/// Rename or move a media category
#[utoipa::path(put, path = "/file-categories/{id}", tag = "files", request_body = CategoryReq, security(("bearer" = [])))]
async fn update_category(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<CategoryReq>,
) -> ApiResult<()> {
    let name = checked_name(&req.name)?;
    let all = file_category::Entity::find().all(&state.db).await?;
    let current = all.iter().find(|c| c.id == id).cloned().ok_or_else(|| AppError::not_found("category"))?;
    if let Some(parent) = req.parent_id {
        if !all.iter().any(|c| c.id == parent) {
            return Err(AppError::bad_request("no such parent category"));
        }
        let moved = subtree(&all, id);
        if moved.contains(&parent) {
            return Err(AppError::bad_request("a category can't go inside itself"));
        }
        // The deepest category it carries along must still fit.
        let below = moved.iter().map(|&c| depth(&all, c) - depth(&all, id)).max().unwrap_or(0);
        if depth(&all, parent) + 1 + below > MAX_DEPTH {
            return Err(AppError::bad_request(format!("categories nest at most {MAX_DEPTH} deep")));
        }
    }
    let mut am = current.into_active_model();
    am.name = Set(name);
    am.parent_id = Set(req.parent_id);
    am.sort = Set(req.sort);
    am.update(&state.db).await?;
    ok_empty()
}

/// Delete a media category; its files and subcategories move up to its parent
#[utoipa::path(delete, path = "/file-categories/{id}", tag = "files", security(("bearer" = [])))]
async fn delete_category(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<()> {
    let category =
        file_category::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("category"))?;
    let txn = state.db.begin().await?;
    file::Entity::update_many()
        .col_expr(file::Column::CategoryId, Expr::value(category.parent_id))
        .filter(file::Column::CategoryId.eq(id))
        .exec(&txn)
        .await?;
    file_category::Entity::update_many()
        .col_expr(file_category::Column::ParentId, Expr::value(category.parent_id))
        .filter(file_category::Column::ParentId.eq(id))
        .exec(&txn)
        .await?;
    file_category::Entity::delete_by_id(id).exec(&txn).await?;
    txn.commit().await?;
    ok_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(id: i64, parent_id: Option<i64>) -> file_category::Model {
        file_category::Model { id, parent_id, name: id.to_string(), sort: 0, created_at: Utc::now().into() }
    }

    #[test]
    fn subtrees_and_depths() {
        let all = [cat(1, None), cat(2, Some(1)), cat(3, Some(2)), cat(4, None), cat(5, Some(1))];
        let mut under = subtree(&all, 1);
        under.sort();
        assert_eq!(under, [1, 2, 3, 5]);
        assert_eq!(subtree(&all, 4), [4]);
        assert_eq!((depth(&all, 1), depth(&all, 3)), (1, 3));
    }
}
