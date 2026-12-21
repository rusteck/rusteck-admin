//! User domain logic. HTTP stays in [`super::api`].

use std::collections::HashMap;

use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QuerySelect, Set, TransactionTrait, sea_query::Expr,
};

use super::dto::{CreateUserReq, ImportError, ImportResult, UpdateUserReq, UserQuery, UserVo, UsersStatusReq};
use crate::{
    api::{PageData, PageQuery, auth::RoleBrief},
    auth::hash_password,
    entity::{department, position, role, user, user_role},
    error::{AppError, FieldError},
    excel::{self, Xlsx},
    middleware::CurrentUser,
    scope::{self, query},
    state::AppState,
};

/// Trims and drops empty optional strings. Shared by several admin forms.
pub fn non_empty(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Column names shared by export, template and import.
const COLUMNS: [&str; 7] = ["username", "nickname", "email", "phone", "roles", "enabled", "password"];

pub async fn list(state: &AppState, current: &CurrentUser, q: &UserQuery) -> Result<PageData<UserVo>, AppError> {
    let select = filtered(state, current, q).await?;
    let (page, page_size) = PageQuery { page: q.page, page_size: q.page_size, keyword: None }.bounds();
    let paginator = select.paginate(&state.db, page_size);
    let total = paginator.num_items().await?;
    let users = paginator.fetch_page(page - 1).await?;
    let list = with_roles(state, users).await?;
    Ok(PageData { list, total, page, page_size })
}

/// Users matching the list filters, within the caller's data scope.
async fn filtered(
    state: &AppState,
    current: &CurrentUser,
    q: &UserQuery,
) -> Result<sea_orm::Select<user::Entity>, AppError> {
    let (enabled, role_id) = (q.enabled, q.role_id);
    let page = PageQuery { page: None, page_size: None, keyword: q.keyword.clone() };
    let mut select = query::users(&state.db, current).await?;
    if let Some(enabled) = enabled {
        select = select.filter(user::Column::Enabled.eq(enabled));
    }
    if let Some(role_id) = role_id {
        let ids: Vec<i64> = user_role::Entity::find()
            .filter(user_role::Column::RoleId.eq(role_id))
            .all(&state.db)
            .await?
            .into_iter()
            .map(|l| l.user_id)
            .collect();
        select = select.filter(user::Column::Id.is_in(ids));
    }
    if let Some(kw) = page.keyword() {
        select = select.filter(
            Condition::any()
                .add(user::Column::Username.like(kw.clone()))
                .add(user::Column::Nickname.like(kw.clone()))
                .add(user::Column::Email.like(kw.clone()))
                .add(user::Column::Phone.like(kw.clone())),
        );
    }
    Ok(select)
}

async fn with_roles(state: &AppState, users: Vec<user::Model>) -> Result<Vec<UserVo>, AppError> {
    let ids: Vec<i64> = users.iter().map(|u| u.id).collect();
    let links = user_role::Entity::find().filter(user_role::Column::UserId.is_in(ids)).all(&state.db).await?;
    let roles: HashMap<i64, role::Model> = role::Entity::find()
        .filter(role::Column::Id.is_in(links.iter().map(|l| l.role_id).collect::<Vec<_>>()))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| (r.id, r))
        .collect();

    Ok(users
        .into_iter()
        .map(|u| UserVo {
            roles: links
                .iter()
                .filter(|l| l.user_id == u.id)
                .filter_map(|l| roles.get(&l.role_id))
                .map(|r| RoleBrief {
                    id: r.id,
                    name: r.name.clone(),
                    code: r.code.clone(),
                    home_path: r.home_path.clone(),
                })
                .collect(),
            id: u.id,
            username: u.username,
            nickname: u.nickname,
            email: u.email,
            phone: u.phone,
            avatar: u.avatar,
            enabled: u.enabled,
            tenant_id: u.tenant_id,
            dept_id: u.dept_id,
            position_id: u.position_id,
            created_at: u.created_at,
        })
        .collect())
}

async fn ensure_org_refs<C: ConnectionTrait>(
    db: &C,
    tenant: i64,
    dept_id: Option<i64>,
    position_id: Option<i64>,
) -> Result<(), AppError> {
    if let Some(id) = dept_id {
        let d = department::Entity::find_by_id(id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::bad_request("unknown department"))?;
        if d.tenant_id != tenant {
            return Err(AppError::bad_request("department belongs to another tenant"));
        }
    }
    if let Some(id) = position_id {
        let p =
            position::Entity::find_by_id(id).one(db).await?.ok_or_else(|| AppError::bad_request("unknown position"))?;
        if p.tenant_id != tenant {
            return Err(AppError::bad_request("position belongs to another tenant"));
        }
    }
    Ok(())
}

/// Replaces a user's roles; they must belong to the user's tenant, and the caller must be allowed
/// to hand out (or take away) every role that changes ([`scope::tenant::ensure_may_assign`]).
async fn set_roles<C: ConnectionTrait>(
    db: &C,
    current: &CurrentUser,
    user_id: i64,
    tenant: i64,
    role_ids: &[i64],
) -> Result<(), AppError> {
    if !role_ids.is_empty() {
        let existing = role::Entity::find()
            .filter(role::Column::Id.is_in(role_ids.to_vec()))
            .filter(role::Column::TenantId.eq(tenant))
            .count(db)
            .await?;
        if existing as usize != role_ids.len() {
            return Err(AppError::bad_request("unknown role id"));
        }
    }
    let held: Vec<i64> = user_role::Entity::find()
        .filter(user_role::Column::UserId.eq(user_id))
        .all(db)
        .await?
        .into_iter()
        .map(|l| l.role_id)
        .collect();
    let changed: Vec<i64> = role_ids
        .iter()
        .filter(|r| !held.contains(r))
        .chain(held.iter().filter(|r| !role_ids.contains(r)))
        .copied()
        .collect();
    scope::tenant::ensure_may_assign(db, current, &changed).await?;
    user_role::Entity::delete_many().filter(user_role::Column::UserId.eq(user_id)).exec(db).await?;
    if !role_ids.is_empty() {
        user_role::Entity::insert_many(
            role_ids.iter().map(|&role_id| user_role::ActiveModel { user_id: Set(user_id), role_id: Set(role_id) }),
        )
        .exec(db)
        .await?;
    }
    Ok(())
}

pub async fn create(state: &AppState, current: &CurrentUser, req: CreateUserReq) -> Result<i64, AppError> {
    let username = req.username.trim().to_string();
    let mut fields = Vec::new();
    if username.is_empty() {
        fields.push(FieldError { field: "username".into(), message: "username is required".into() });
    }
    if req.password.len() < 6 {
        fields.push(FieldError { field: "password".into(), message: "password must be at least 6 characters".into() });
    }
    if !fields.is_empty() {
        return Err(AppError::validation(fields));
    }
    if user::Entity::find().filter(user::Column::Username.eq(&username)).count(&state.db).await? > 0 {
        return Err(AppError::Conflict(format!("username {username} already exists")));
    }
    let tenant = scope::tenant::for_new(current, req.tenant_id);
    scope::tenant::check_room(&state.db, tenant, 1).await?;
    let mut role_ids = req.role_ids.clone();
    role_ids.sort_unstable();
    role_ids.dedup();
    let now = Utc::now();
    let txn = state.db.begin().await?;
    ensure_org_refs(&txn, tenant, req.dept_id, req.position_id).await?;
    let created = user::ActiveModel {
        tenant_id: Set(tenant),
        nickname: Set(if req.nickname.trim().is_empty() { username.clone() } else { req.nickname.trim().into() }),
        username: Set(username),
        password: Set(hash_password(&req.password).await?),
        email: Set(non_empty(req.email)),
        phone: Set(non_empty(req.phone)),
        avatar: Set(None),
        enabled: Set(req.enabled.unwrap_or(true)),
        dept_id: Set(req.dept_id),
        position_id: Set(req.position_id),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    set_roles(&txn, current, created.id, tenant, &role_ids).await?;
    txn.commit().await?;
    Ok(created.id)
}

pub async fn update(state: &AppState, current: &CurrentUser, id: i64, req: UpdateUserReq) -> Result<(), AppError> {
    let u = query::ensure_user(&state.db, current, id).await?;
    scope::tenant::ensure_not_admin_account(&state.db, current, &[id]).await?;
    if id == current.id && !req.enabled {
        return Err(AppError::bad_request("you cannot disable your own account"));
    }
    let mut role_ids = req.role_ids;
    role_ids.sort_unstable();
    role_ids.dedup();
    let tenant = u.tenant_id;
    let txn = state.db.begin().await?;
    ensure_org_refs(&txn, tenant, req.dept_id, req.position_id).await?;
    let mut am = u.into_active_model();
    am.nickname = Set(req.nickname.trim().to_string());
    am.email = Set(non_empty(req.email));
    am.phone = Set(non_empty(req.phone));
    am.enabled = Set(req.enabled);
    am.dept_id = Set(req.dept_id);
    am.position_id = Set(req.position_id);
    am.updated_at = Set(Utc::now().into());
    am.update(&txn).await?;
    set_roles(&txn, current, id, tenant, &role_ids).await?;
    txn.commit().await?;
    Ok(())
}

pub async fn delete_one(state: &AppState, current: &CurrentUser, id: i64) -> Result<(), AppError> {
    if id == current.id {
        return Err(AppError::bad_request("you cannot delete your own account"));
    }
    query::ensure_users(&state.db, current, &[id]).await?;
    scope::tenant::ensure_not_admin_account(&state.db, current, &[id]).await?;
    let txn = state.db.begin().await?;
    user_role::Entity::delete_many().filter(user_role::Column::UserId.eq(id)).exec(&txn).await?;
    let res = user::Entity::delete_by_id(id).exec(&txn).await?;
    if res.rows_affected == 0 {
        return Err(AppError::not_found("user"));
    }
    txn.commit().await?;
    Ok(())
}

pub async fn delete_many(state: &AppState, current: &CurrentUser, ids: Vec<i64>) -> Result<u64, AppError> {
    if ids.is_empty() {
        return Err(AppError::bad_request("no ids given"));
    }
    query::ensure_users(&state.db, current, &ids).await?;
    scope::tenant::ensure_not_admin_account(&state.db, current, &ids).await?;
    if ids.contains(&current.id) {
        return Err(AppError::bad_request("you cannot delete your own account"));
    }
    let txn = state.db.begin().await?;
    user_role::Entity::delete_many().filter(user_role::Column::UserId.is_in(ids.clone())).exec(&txn).await?;
    let res = user::Entity::delete_many().filter(user::Column::Id.is_in(ids)).exec(&txn).await?;
    txn.commit().await?;
    Ok(res.rows_affected)
}

/// Updates the password hash. Caller should end sessions afterwards.
pub async fn reset_password(
    state: &AppState,
    current: &CurrentUser,
    id: i64,
    password: &str,
) -> Result<user::Model, AppError> {
    if password.len() < 6 {
        return Err(AppError::bad_request("password must be at least 6 characters"));
    }
    let u = query::ensure_user(&state.db, current, id).await?;
    scope::tenant::ensure_not_admin_account(&state.db, current, &[id]).await?;
    let mut am = u.into_active_model();
    am.password = Set(hash_password(password).await?);
    am.updated_at = Set(Utc::now().into());
    Ok(am.update(&state.db).await?)
}

pub async fn set_status(state: &AppState, current: &CurrentUser, req: UsersStatusReq) -> Result<u64, AppError> {
    if req.ids.is_empty() {
        return Err(AppError::bad_request("no ids given"));
    }
    query::ensure_users(&state.db, current, &req.ids).await?;
    scope::tenant::ensure_not_admin_account(&state.db, current, &req.ids).await?;
    if !req.enabled && req.ids.contains(&current.id) {
        return Err(AppError::bad_request("you cannot disable your own account"));
    }
    let res = user::Entity::update_many()
        .col_expr(user::Column::Enabled, Expr::value(req.enabled))
        .col_expr(user::Column::UpdatedAt, Expr::value(DateTime::<FixedOffset>::from(Utc::now())))
        .filter(user::Column::Id.is_in(req.ids))
        .exec(&state.db)
        .await?;
    Ok(res.rows_affected)
}

pub async fn export(state: &AppState, current: &CurrentUser, q: &UserQuery) -> Result<Xlsx, AppError> {
    let users = filtered(state, current, q).await?.limit(excel::MAX_EXPORT_ROWS).all(&state.db).await?;
    let rows = with_roles(state, users)
        .await?
        .into_iter()
        .map(|u| {
            let roles = u.roles.iter().map(|r| r.code.as_str()).collect::<Vec<_>>().join(",");
            vec![
                u.username.into(),
                u.nickname.into(),
                u.email.into(),
                u.phone.into(),
                roles.into(),
                if u.enabled { "yes" } else { "no" }.into(),
                "".into(),
                u.created_at.format("%Y-%m-%d %H:%M:%S").to_string().into(),
            ]
        })
        .collect();
    let mut headers = COLUMNS.to_vec();
    headers.push("created_at");
    let bytes = excel::workbook("users", &headers, rows)?;
    Ok(Xlsx { filename: format!("users-{}.xlsx", Utc::now().format("%Y%m%d-%H%M%S")), bytes })
}

pub fn import_template() -> Result<Xlsx, AppError> {
    let example = vec![
        "zhangsan".into(),
        "张三".into(),
        "zhangsan@example.com".into(),
        "13800138000".into(),
        "user".into(),
        "yes".into(),
        "change-me-123".into(),
    ];
    let bytes = excel::workbook("users", &COLUMNS, vec![example])?;
    Ok(Xlsx { filename: "users-template.xlsx".into(), bytes })
}

pub async fn import(state: &AppState, current: &CurrentUser, bytes: &[u8]) -> Result<ImportResult, AppError> {
    let tenant = scope::tenant::for_new(current, None);
    let rows = excel::read_rows(bytes)?;
    if rows.first().is_some_and(|r| !r.contains_key("username")) {
        return Err(AppError::bad_request("the first row must hold column names; download the template"));
    }
    let roles: HashMap<String, i64> = role::Entity::find()
        .filter(role::Column::TenantId.eq(tenant))
        .all(&state.db)
        .await?
        .into_iter()
        .map(|r| (r.code, r.id))
        .collect();
    let mut result = ImportResult { created: 0, skipped: 0, errors: Vec::new() };
    for row in rows {
        let line: usize = row["#"].parse().unwrap_or(0);
        let get = |k: &str| row.get(k).cloned().unwrap_or_default();
        let username = get("username");
        let fail = |message: String| ImportError { row: line, message };
        if username.is_empty() {
            result.errors.push(fail("username is empty".into()));
            continue;
        }
        if user::Entity::find().filter(user::Column::Username.eq(&username)).count(&state.db).await? > 0 {
            result.skipped += 1;
            continue;
        }
        let password = get("password");
        if password.chars().count() < 6 {
            result.errors.push(fail(format!("{username}: password must be at least 6 characters")));
            continue;
        }
        let mut role_ids = Vec::new();
        let mut unknown = Vec::new();
        for code in get("roles").split([',', '，', ';']).map(str::trim).filter(|c| !c.is_empty()) {
            match roles.get(code) {
                Some(id) => role_ids.push(*id),
                None => unknown.push(code.to_owned()),
            }
        }
        if !unknown.is_empty() {
            result.errors.push(fail(format!("{username}: unknown role {}", unknown.join(", "))));
            continue;
        }
        role_ids.sort_unstable();
        role_ids.dedup();
        if let Err(e) = scope::tenant::ensure_may_assign(&state.db, current, &role_ids).await {
            result.errors.push(fail(format!("{username}: {e}")));
            continue;
        }
        let enabled = !matches!(get("enabled").to_lowercase().as_str(), "no" | "false" | "0" | "否" | "禁用");
        let nickname = Some(get("nickname")).filter(|n| !n.is_empty()).unwrap_or_else(|| username.clone());
        let now = Utc::now();
        if scope::tenant::check_room(&state.db, tenant, 1).await.is_err() {
            result.errors.push(fail(format!("{username}: the organization has reached its user limit")));
            continue;
        }
        let txn = state.db.begin().await?;
        let created = user::ActiveModel {
            tenant_id: Set(tenant),
            username: Set(username),
            password: Set(hash_password(&password).await?),
            nickname: Set(nickname),
            email: Set(non_empty(Some(get("email")))),
            phone: Set(non_empty(Some(get("phone")))),
            enabled: Set(enabled),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        set_roles(&txn, current, created.id, tenant, &role_ids).await?;
        txn.commit().await?;
        result.created += 1;
    }
    Ok(result)
}
