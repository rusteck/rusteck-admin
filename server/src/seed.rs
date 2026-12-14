//! First-run data: roles, menus and the default accounts. Runs only on an empty database.

use chrono::Utc;
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait, PaginatorTrait, Set, TransactionTrait};

use crate::{
    auth::hash_password,
    entity::{menu, role, role_menu, user, user_role},
    middleware::auth::ADMIN_ROLE,
};

/// (key, parent key, title, path, component, icon, sort, hidden)
type MenuSeed = (&'static str, &'static str, &'static str, &'static str, Option<&'static str>, &'static str, i32, bool);

const MENUS: &[MenuSeed] = &[
    ("dashboard", "", "Dashboard", "/dashboard", Some("dashboard"), "LayoutDashboard", 1, false),
    ("system", "", "System", "/system", None, "Settings", 10, false),
    ("users", "system", "Users", "/system/users", Some("system/users"), "Users", 1, false),
    ("roles", "system", "Roles", "/system/roles", Some("system/roles"), "ShieldCheck", 2, false),
    ("menus", "system", "Menus", "/system/menus", Some("system/menus"), "ListTree", 3, false),
    ("apis", "system", "APIs", "/system/apis", Some("system/apis"), "Webhook", 4, false),
    ("logs", "system", "Operation Logs", "/system/logs", Some("system/logs"), "ScrollText", 5, false),
    ("profile", "", "Profile", "/profile", Some("profile"), "UserRound", 99, true),
];

/// Menus every non-admin role starts with.
const BASIC_MENUS: &[&str] = &["dashboard", "profile"];

pub async fn run(db: &DatabaseConnection) -> anyhow::Result<()> {
    if user::Entity::find().count(db).await? > 0 {
        return Ok(());
    }
    tracing::info!("empty database: seeding default roles, menus and accounts");
    let now = Utc::now();
    let txn = db.begin().await?;

    let new_role = |name: &str, code: &str, description: &str| role::ActiveModel {
        name: Set(name.into()),
        code: Set(code.into()),
        description: Set(Some(description.into())),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    };
    let admin_role = new_role("Super Admin", ADMIN_ROLE, "Full access to every API").insert(&txn).await?;
    let user_role_ = new_role("User", "user", "Dashboard and own profile only").insert(&txn).await?;

    let mut ids = std::collections::HashMap::new();
    for &(key, parent, title, path, component, icon, sort, hidden) in MENUS {
        let created = menu::ActiveModel {
            parent_id: Set(if parent.is_empty() { 0 } else { ids[parent] }),
            title: Set(title.into()),
            path: Set(path.into()),
            component: Set(component.map(Into::into)),
            icon: Set(Some(icon.into())),
            sort: Set(sort),
            hidden: Set(hidden),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        ids.insert(key, created.id);
    }
    for &key in BASIC_MENUS {
        role_menu::ActiveModel { role_id: Set(user_role_.id), menu_id: Set(ids[key]) }.insert(&txn).await?;
    }

    for (username, nickname, role_id) in
        [("admin", "Administrator", admin_role.id), ("demo", "Demo User", user_role_.id)]
    {
        let u = user::ActiveModel {
            username: Set(username.into()),
            password: Set(hash_password("123456")?),
            nickname: Set(nickname.into()),
            email: Set(None),
            phone: Set(None),
            avatar: Set(None),
            enabled: Set(true),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        user_role::ActiveModel { user_id: Set(u.id), role_id: Set(role_id) }.insert(&txn).await?;
    }
    txn.commit().await?;
    tracing::warn!("default accounts admin/123456 and demo/123456 created; change these passwords");
    Ok(())
}
