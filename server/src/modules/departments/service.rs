//! Department tree CRUD, tenant-scoped.

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, Set,
};

use super::dto::{DepartmentList, DepartmentNode, DepartmentReq, DepartmentVo};
use crate::{
    entity::{department, user},
    error::AppError,
    middleware::CurrentUser,
    scope::tenant,
    state::AppState,
};

const MAX_DEPTH: usize = 8;

/// `id` and every department under it.
pub fn subtree(all: &[department::Model], id: i64) -> Vec<i64> {
    let mut out = vec![id];
    let mut i = 0;
    while i < out.len() {
        let parent = out[i];
        out.extend(all.iter().filter(|d| d.parent_id == Some(parent)).map(|d| d.id));
        i += 1;
    }
    out
}

fn depth(all: &[department::Model], id: i64) -> usize {
    let mut depth = 0;
    let mut at = Some(id);
    while let Some(id) = at {
        depth += 1;
        at = all.iter().find(|d| d.id == id).and_then(|d| d.parent_id);
        if depth > all.len() {
            break;
        }
    }
    depth
}

fn build_tree(list: &[DepartmentVo]) -> Vec<DepartmentNode> {
    use std::collections::HashMap;
    let ids: std::collections::HashSet<i64> = list.iter().map(|d| d.id).collect();
    let mut by_parent: HashMap<i64, Vec<&DepartmentVo>> = HashMap::new();
    for d in list {
        let parent = d.parent_id.filter(|p| ids.contains(p)).unwrap_or(0);
        by_parent.entry(parent).or_default().push(d);
    }
    fn attach(parent: i64, by_parent: &mut HashMap<i64, Vec<&DepartmentVo>>) -> Vec<DepartmentNode> {
        let Some(items) = by_parent.remove(&parent) else { return Vec::new() };
        let mut items: Vec<&DepartmentVo> = items;
        items.sort_by(|a, b| a.sort.cmp(&b.sort).then(a.id.cmp(&b.id)));
        items
            .into_iter()
            .map(|d| DepartmentNode { dept: d.clone(), children: attach(d.id, by_parent) })
            .collect()
    }
    attach(0, &mut by_parent)
}

async fn tenant_list(state: &AppState, current: &CurrentUser) -> Result<Vec<department::Model>, AppError> {
    let mut q = department::Entity::find().order_by_asc(department::Column::Sort).order_by_asc(department::Column::Id);
    if let Some(t) = tenant::scope(current) {
        q = q.filter(department::Column::TenantId.eq(t));
    }
    Ok(q.all(&state.db).await?)
}

fn to_vo(d: department::Model) -> DepartmentVo {
    DepartmentVo {
        id: d.id,
        parent_id: d.parent_id,
        name: d.name,
        sort: d.sort,
        enabled: d.enabled,
        tenant_id: d.tenant_id,
        created_at: d.created_at,
    }
}

pub async fn find(state: &AppState, current: &CurrentUser, id: i64) -> Result<department::Model, AppError> {
    let d = department::Entity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::not_found("department"))?;
    tenant::ensure_own(current, d.tenant_id, "department")?;
    Ok(d)
}

pub async fn list(state: &AppState, current: &CurrentUser) -> Result<DepartmentList, AppError> {
    let rows = tenant_list(state, current).await?;
    let list: Vec<DepartmentVo> = rows.iter().cloned().map(to_vo).collect();
    let tree = build_tree(&list);
    Ok(DepartmentList { list, tree })
}

async fn ensure_parent(
    state: &AppState,
    current: &CurrentUser,
    tenant_id: i64,
    parent_id: Option<i64>,
) -> Result<(), AppError> {
    let Some(pid) = parent_id else { return Ok(()); };
    let p = find(state, current, pid).await?;
    if p.tenant_id != tenant_id {
        return Err(AppError::bad_request("parent department belongs to another tenant"));
    }
    Ok(())
}

pub async fn create(state: &AppState, current: &CurrentUser, req: DepartmentReq) -> Result<i64, AppError> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("name is required"));
    }
    let tenant_id = tenant::for_new(current, None);
    ensure_parent(state, current, tenant_id, req.parent_id).await?;
    if let Some(pid) = req.parent_id {
        let all = tenant_list(state, current).await?;
        if depth(&all, pid) >= MAX_DEPTH {
            return Err(AppError::bad_request(format!("departments nest at most {MAX_DEPTH} levels deep")));
        }
    }
    let now = Utc::now();
    let created = department::ActiveModel {
        tenant_id: Set(tenant_id),
        parent_id: Set(req.parent_id),
        name: Set(name),
        sort: Set(req.sort),
        enabled: Set(req.enabled),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&state.db)
    .await?;
    Ok(created.id)
}

pub async fn update(
    state: &AppState,
    current: &CurrentUser,
    id: i64,
    req: DepartmentReq,
) -> Result<(), AppError> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::bad_request("name is required"));
    }
    let d = find(state, current, id).await?;
    if req.parent_id == Some(id) {
        return Err(AppError::bad_request("a department cannot be its own parent"));
    }
    ensure_parent(state, current, d.tenant_id, req.parent_id).await?;
    let all = tenant_list(state, current).await?;
    if let Some(pid) = req.parent_id {
        let desc = subtree(&all, id);
        if desc.contains(&pid) {
            return Err(AppError::bad_request("cannot move a department under its own descendant"));
        }
        if depth(&all, pid) >= MAX_DEPTH {
            return Err(AppError::bad_request(format!("departments nest at most {MAX_DEPTH} levels deep")));
        }
    }
    let mut am = d.into_active_model();
    am.name = Set(name);
    am.parent_id = Set(req.parent_id);
    am.sort = Set(req.sort);
    am.enabled = Set(req.enabled);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    Ok(())
}

pub async fn delete_one(state: &AppState, current: &CurrentUser, id: i64) -> Result<(), AppError> {
    let d = find(state, current, id).await?;
    let all = tenant_list(state, current).await?;
    if all.iter().any(|x| x.parent_id == Some(id)) {
        return Err(AppError::bad_request("remove child departments first"));
    }
    if user::Entity::find().filter(user::Column::DeptId.eq(id)).count(&state.db).await? > 0 {
        return Err(AppError::bad_request("users are still assigned to this department"));
    }
    department::Entity::delete_by_id(d.id).exec(&state.db).await?;
    Ok(())
}