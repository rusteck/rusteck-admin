//! Position CRUD, tenant-scoped.

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, Set,
};

use super::dto::{PositionReq, PositionVo};
use crate::{
    entity::{position, user},
    error::AppError,
    middleware::CurrentUser,
    scope::tenant,
    state::AppState,
};

pub async fn find(state: &AppState, current: &CurrentUser, id: i64) -> Result<position::Model, AppError> {
    let p = position::Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("position"))?;
    tenant::ensure_own(current, p.tenant_id, "position")?;
    Ok(p)
}

pub async fn list(state: &AppState, current: &CurrentUser) -> Result<Vec<PositionVo>, AppError> {
    let mut q = position::Entity::find().order_by_asc(position::Column::Sort).order_by_asc(position::Column::Id);
    if let Some(t) = tenant::scope(current) {
        q = q.filter(position::Column::TenantId.eq(t));
    }
    Ok(q.all(&state.db)
        .await?
        .into_iter()
        .map(|p| PositionVo {
            id: p.id,
            name: p.name,
            code: p.code,
            sort: p.sort,
            enabled: p.enabled,
            tenant_id: p.tenant_id,
            created_at: p.created_at,
        })
        .collect())
}

/// Codes are unique per tenant, like role codes (the database enforces it too, for racing
/// requests): another tenant's positions are neither a clash nor something to reveal.
async fn validate_code(state: &AppState, tenant_id: i64, code: &str, self_id: Option<i64>) -> Result<(), AppError> {
    let clash = position::Entity::find()
        .filter(position::Column::TenantId.eq(tenant_id))
        .filter(position::Column::Code.eq(code))
        .filter(position::Column::Id.ne(self_id.unwrap_or(0)))
        .count(&state.db)
        .await?;
    if clash > 0 {
        return Err(AppError::Conflict(format!("position code {code} already exists")));
    }
    Ok(())
}

pub async fn create(state: &AppState, current: &CurrentUser, req: PositionReq) -> Result<i64, AppError> {
    let name = req.name.trim().to_string();
    let code = req.code.trim().to_string();
    if name.is_empty() || code.is_empty() {
        return Err(AppError::bad_request("name and code are required"));
    }
    let tenant_id = tenant::for_new(current, None);
    validate_code(state, tenant_id, &code, None).await?;
    let now = Utc::now();
    let created = position::ActiveModel {
        tenant_id: Set(tenant_id),
        name: Set(name),
        code: Set(code),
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

pub async fn update(state: &AppState, current: &CurrentUser, id: i64, req: PositionReq) -> Result<(), AppError> {
    let name = req.name.trim().to_string();
    let code = req.code.trim().to_string();
    if name.is_empty() || code.is_empty() {
        return Err(AppError::bad_request("name and code are required"));
    }
    let p = find(state, current, id).await?;
    validate_code(state, p.tenant_id, &code, Some(id)).await?;
    let mut am = p.into_active_model();
    am.name = Set(name);
    am.code = Set(code);
    am.sort = Set(req.sort);
    am.enabled = Set(req.enabled);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    Ok(())
}

pub async fn delete_one(state: &AppState, current: &CurrentUser, id: i64) -> Result<(), AppError> {
    let p = find(state, current, id).await?;
    if user::Entity::find().filter(user::Column::PositionId.eq(id)).count(&state.db).await? > 0 {
        return Err(AppError::bad_request("users are still assigned to this position"));
    }
    position::Entity::delete_by_id(p.id).exec(&state.db).await?;
    Ok(())
}
