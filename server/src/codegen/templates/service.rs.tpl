//! __TITLE_DOC__ domain logic. HTTP stays in [`super::api`].

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, __CONDITION__EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder,
    QuerySelect, Select, Set,
};

use super::{
    dto::{Filters, OptionItem, Req},
    entity::{ActiveModel, Column, Entity, Model},
};
use crate::{
    api::{PageData, PageQuery},
    error::AppError,
    excel::{self, Cell, Xlsx},
    middleware::CurrentUser,
    scope::tenant,
    state::AppState,
};

/// The records a list or export shows, newest first.
pub fn filtered(__Q__: &PageQuery, __F__: &Filters, tenant_scope: Option<i64>) -> Select<Entity> {
    __QUERY_MUT__query = Entity::find().order_by_desc(Column::Id);
__TENANT_FILTER____SEARCH____FILTERS__    query
}

pub async fn list(
    state: &AppState,
    current: &CurrentUser,
    q: &PageQuery,
    f: &Filters,
) -> Result<PageData<Model>, AppError> {
    let (page, page_size) = q.bounds();
    let paginator = filtered(q, f, tenant::scope(current)).paginate(__DB__, page_size);
    let total = paginator.num_items().await?;
    let list = paginator.fetch_page(page - 1).await?;
    Ok(PageData { list, total, page, page_size })
}

pub async fn create(state: &AppState, __CURRENT__: &CurrentUser, req: Req) -> Result<__ID__, AppError> {
    req.validate()?;
__NOW__    let created = ActiveModel {
__CREATE_SETS____TENANT_SET__        ..Default::default()
    }
    .insert(__DB__)
    .await?;
    Ok(created.id__ID_INTO__)
}

pub async fn update(state: &AppState, __CURRENT__: &CurrentUser, id: __ID__, req: Req) -> Result<(), AppError> {
    req.validate()?;
    let found = Entity::find_by_id(id).one(__DB__).await?.ok_or_else(|| AppError::not_found("record"))?;
__TENANT_CHECK__    let mut am = found.into_active_model();
__UPDATE_SETS__    am.update(__DB__).await?;
    Ok(())
}

pub async fn delete_many(state: &AppState, __CURRENT__: &CurrentUser, ids: Vec<__ID__>) -> Result<u64, AppError> {
    let doomed = Entity::delete_many().filter(Column::Id.is_in(ids));
__TENANT_DELETE__    let res = doomed.exec(__DB__).await?;
    Ok(res.rows_affected)
}

pub async fn export(
    state: &AppState,
    current: &CurrentUser,
    q: &PageQuery,
    f: &Filters,
) -> Result<Xlsx, AppError> {
    let found = filtered(q, f, tenant::scope(current)).limit(excel::MAX_EXPORT_ROWS).all(__DB__).await?;
    let rows: Vec<Vec<Cell>> = found
        .into_iter()
        .map(|r| {
            vec![
__EXPORT_CELLS__            ]
        })
        .collect();
    let bytes = excel::workbook("__NAME__", &[__EXPORT_HEADERS__], rows)?;
    Ok(Xlsx { filename: format!("__NAME__-{}.xlsx", Utc::now().format("%Y%m%d-%H%M%S")), bytes })
}

pub async fn options(state: &AppState, current: &CurrentUser) -> Result<Vec<OptionItem>, AppError> {
    let filters = Filters::default();
    let found = filtered(&PageQuery::default(), &filters, tenant::scope(current)).limit(1000).all(__DB__).await?;
    Ok(found.into_iter().map(|r| OptionItem { value: r.id__ID_INTO__, label: __LABEL__ }).collect())
}