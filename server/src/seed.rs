//! Seed data, applied as named steps that each run once per database (recorded in
//! `sys_seed_history`). The `base` step creates the default roles, menus and accounts on an empty
//! database; later steps add the menus of newer features, on new and upgraded installs alike.
//! Adding a feature with a page: append a step to [`STEPS`].

use std::collections::HashSet;

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, PaginatorTrait, QueryFilter,
    Set, TransactionTrait,
};

use crate::{
    auth::hash_password,
    entity::{menu, role, role_menu, seed_history, user, user_role},
    middleware::auth::ADMIN_ROLE,
};

/// A menu entry and the action buttons inside it.
pub struct Page {
    /// Path of the parent menu; `""` for top level.
    pub parent: &'static str,
    pub title: &'static str,
    pub path: &'static str,
    /// `None` for a directory.
    pub component: Option<&'static str>,
    pub icon: &'static str,
    pub sort: i32,
    pub hidden: bool,
    /// External address or same-origin path this entry opens instead of a page.
    pub link: Option<&'static str>,
    /// With `link`: shown in a frame inside the app.
    pub embed: bool,
    /// (title, permission code)
    pub buttons: &'static [(&'static str, &'static str)],
}

pub const fn page(
    parent: &'static str,
    title: &'static str,
    path: &'static str,
    component: Option<&'static str>,
    icon: &'static str,
    sort: i32,
    buttons: &'static [(&'static str, &'static str)],
) -> Page {
    Page { parent, title, path, component, icon, sort, hidden: false, link: None, embed: false, buttons }
}

const BASE_PAGES: &[Page] = &[
    page("", "Dashboard", "/dashboard", Some("dashboard"), "LayoutDashboard", 1, &[]),
    page("", "System", "/system", None, "Settings", 10, &[]),
    page(
        "/system",
        "Users",
        "/system/users",
        Some("system/users"),
        "Users",
        1,
        &[
            ("Create", "system:user:create"),
            ("Edit", "system:user:edit"),
            ("Delete", "system:user:delete"),
            ("Reset password", "system:user:reset-password"),
        ],
    ),
    page(
        "/system",
        "Roles",
        "/system/roles",
        Some("system/roles"),
        "ShieldCheck",
        2,
        &[
            ("Create", "system:role:create"),
            ("Edit", "system:role:edit"),
            ("Delete", "system:role:delete"),
            ("Assign permissions", "system:role:grant"),
        ],
    ),
    page(
        "/system",
        "Menus",
        "/system/menus",
        Some("system/menus"),
        "ListTree",
        3,
        &[("Create", "system:menu:create"), ("Edit", "system:menu:edit"), ("Delete", "system:menu:delete")],
    ),
    page(
        "/system",
        "APIs",
        "/system/apis",
        Some("system/apis"),
        "Webhook",
        4,
        &[
            ("Create", "system:api:create"),
            ("Edit", "system:api:edit"),
            ("Delete", "system:api:delete"),
            ("Sync", "system:api:sync"),
        ],
    ),
    page(
        "/system",
        "Operation Logs",
        "/system/logs",
        Some("system/logs"),
        "ScrollText",
        8,
        &[("Delete", "system:log:delete")],
    ),
    page("/system", "Server Monitor", "/system/server", Some("system/server"), "Gauge", 11, &[]),
    Page { hidden: true, ..page("", "Profile", "/profile", Some("profile"), "UserRound", 99, &[]) },
];

/// Pages every non-admin role starts with.
const BASIC_PAGES: &[&str] = &["/dashboard", "/profile"];

const LOGIN_LOG_PAGES: &[Page] = &[page(
    "/system",
    "Login Logs",
    "/system/login-logs",
    Some("system/login-logs"),
    "LogIn",
    9,
    &[("Delete", "system:login-log:delete")],
)];

const DICT_PARAM_PAGES: &[Page] = &[
    page(
        "/system",
        "Dictionaries",
        "/system/dicts",
        Some("system/dicts"),
        "BookA",
        5,
        &[("Create", "system:dict:create"), ("Edit", "system:dict:edit"), ("Delete", "system:dict:delete")],
    ),
    page(
        "/system",
        "Parameters",
        "/system/params",
        Some("system/params"),
        "SlidersHorizontal",
        6,
        &[("Create", "system:param:create"), ("Edit", "system:param:edit"), ("Delete", "system:param:delete")],
    ),
];

/// (label, value, color)
type DictItemSeed = (&'static str, &'static str, &'static str);

async fn setup_flag(txn: &DatabaseTransaction, fresh: bool) -> anyhow::Result<()> {
    use crate::entity::param;
    let now = Utc::now();
    param::ActiveModel {
        key: Set(crate::api::setup::INITIALIZED.into()),
        name: Set("Setup completed".into()),
        value: Set((!fresh).to_string()),
        description: Set(Some("false shows the first-run wizard".into())),
        public: Set(false),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    }
    .insert(txn)
    .await?;
    Ok(())
}

const CODEGEN_PAGES: &[Page] =
    &[page("/system", "Code Generator", "/system/codegen", Some("system/codegen"), "Code", 15, &[])];

const PLUGIN_PAGES: &[Page] =
    &[page("/system", "Plugins", "/system/plugins", Some("system/plugins"), "Puzzle", 14, &[])];

const JOB_PAGES: &[Page] = &[page(
    "/system",
    "Jobs",
    "/system/jobs",
    Some("system/jobs"),
    "Timer",
    10,
    &[
        ("Create", "system:job:create"),
        ("Edit", "system:job:edit"),
        ("Delete", "system:job:delete"),
        ("Run", "system:job:run"),
    ],
)];

/// Housekeeping jobs. Only the token cleanup is on: deleting logs is the owner's call.
async fn default_jobs(txn: &DatabaseTransaction) -> anyhow::Result<()> {
    use crate::entity::job;
    let jobs = [
        ("Clean revoked tokens", "clean_revoked_tokens", "0 * * * *", "{}", true),
        ("Clean operation logs", "clean_operation_logs", "0 3 * * *", r#"{"keep_days":90}"#, false),
        ("Clean login logs", "clean_login_logs", "10 3 * * *", r#"{"keep_days":90}"#, false),
        ("Clean job runs", "clean_job_logs", "20 3 * * *", r#"{"keep_days":30}"#, false),
    ];
    let now = Utc::now();
    for (name, handler, cron, args, enabled) in jobs {
        if job::Entity::find().filter(job::Column::Handler.eq(handler)).one(txn).await?.is_some() {
            continue;
        }
        let next = crate::jobs::next_run(cron, now).map_err(anyhow::Error::msg)?;
        job::ActiveModel {
            name: Set(name.into()),
            handler: Set(handler.into()),
            cron: Set(cron.into()),
            args: Set(args.into()),
            enabled: Set(enabled),
            description: Set(None),
            next_run_at: Set(enabled.then_some(next)),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(txn)
        .await?;
    }
    Ok(())
}

/// Import and export buttons on existing pages (pages are matched by path).
const EXCEL_BUTTONS: &[Page] = &[
    page(
        "/system",
        "Users",
        "/system/users",
        Some("system/users"),
        "Users",
        1,
        &[("Import", "system:user:import"), ("Export", "system:user:export")],
    ),
    page(
        "/system",
        "Operation Logs",
        "/system/logs",
        Some("system/logs"),
        "ScrollText",
        8,
        &[("Export", "system:log:export")],
    ),
    page(
        "/system",
        "Login Logs",
        "/system/login-logs",
        Some("system/login-logs"),
        "LogIn",
        9,
        &[("Export", "system:login-log:export")],
    ),
];

/// Examples of the two kinds of link menu: embedded in the app, and opened in a new tab.
const LINK_PAGES: &[Page] = &[
    Page {
        link: Some("/swagger-ui/"),
        embed: true,
        ..page("/system", "API Docs", "/system/api-docs", None, "BookOpen", 13, &[])
    },
    Page {
        link: Some("https://github.com/rusteck/rusteck-admin"),
        ..page("", "GitHub", "/github", None, "ExternalLink", 99, &[])
    },
];

const FILE_PAGES: &[Page] = &[page(
    "/system",
    "Files",
    "/system/files",
    Some("system/files"),
    "FolderOpen",
    7,
    &[("Upload", "system:file:upload"), ("Rename", "system:file:edit"), ("Delete", "system:file:delete")],
)];

/// Example dictionaries and the parameters the UI reads.
async fn dicts_params(txn: &DatabaseTransaction) -> anyhow::Result<()> {
    use crate::entity::{dict, dict_item, param};
    let now = Utc::now();
    let dicts: &[(&str, &str, &[DictItemSeed])] = &[
        ("Gender", "gender", &[("Male", "1", "blue"), ("Female", "2", "rose"), ("Unknown", "0", "default")]),
        ("Yes / No", "yes_no", &[("Yes", "1", "green"), ("No", "0", "default")]),
    ];
    for &(name, code, items) in dicts {
        if dict::Entity::find().filter(dict::Column::Code.eq(code)).one(txn).await?.is_some() {
            continue;
        }
        let d = dict::ActiveModel {
            name: Set(name.into()),
            code: Set(code.into()),
            description: Set(None),
            enabled: Set(true),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(txn)
        .await?;
        for (sort, &(label, value, color)) in (1..).zip(items) {
            dict_item::ActiveModel {
                dict_id: Set(d.id),
                label: Set(label.into()),
                value: Set(value.into()),
                color: Set(Some(color.into())),
                sort: Set(sort),
                enabled: Set(true),
                created_at: Set(now.into()),
                updated_at: Set(now.into()),
                ..Default::default()
            }
            .insert(txn)
            .await?;
        }
    }
    let params = [
        ("site.name", "Site name", "rusteck", "Shown in the sidebar, login page and browser tab."),
        ("site.footer", "Footer text", "", "Replaces the default footer when set."),
    ];
    for (key, name, value, description) in params {
        if param::Entity::find().filter(param::Column::Key.eq(key)).one(txn).await?.is_some() {
            continue;
        }
        param::ActiveModel {
            key: Set(key.into()),
            name: Set(name.into()),
            value: Set(value.into()),
            description: Set(Some(description.into())),
            public: Set(true),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(txn)
        .await?;
    }
    Ok(())
}

/// Seed steps in order. Never rename or reorder a released step: the name is what marks it done.
const STEPS: &[&str] =
    &["base", "login_logs", "dicts_params", "files", "menu_links", "excel", "jobs", "plugins", "codegen", "setup"];

async fn apply(txn: &DatabaseTransaction, step: &str, fresh: bool) -> anyhow::Result<()> {
    match step {
        "base" => base(txn).await,
        "login_logs" => ensure_pages(txn, LOGIN_LOG_PAGES).await,
        "files" => ensure_pages(txn, FILE_PAGES).await,
        "menu_links" => ensure_pages(txn, LINK_PAGES).await,
        "excel" => ensure_pages(txn, EXCEL_BUTTONS).await,
        "plugins" => ensure_pages(txn, PLUGIN_PAGES).await,
        "codegen" => ensure_pages(txn, CODEGEN_PAGES).await,
        // Installs that predate the wizard are already set up.
        "setup" => setup_flag(txn, fresh).await,
        "jobs" => {
            ensure_pages(txn, JOB_PAGES).await?;
            default_jobs(txn).await
        }
        "dicts_params" => {
            ensure_pages(txn, DICT_PARAM_PAGES).await?;
            dicts_params(txn).await
        }
        other => anyhow::bail!("unknown seed step {other}"),
    }
}

pub async fn run(db: &DatabaseConnection) -> anyhow::Result<()> {
    let applied: HashSet<String> = seed_history::Entity::find().all(db).await?.into_iter().map(|s| s.name).collect();
    // A database seeded before steps were recorded already has the base data.
    let fresh = user::Entity::find().count(db).await? == 0;
    for &step in STEPS {
        if applied.contains(step) {
            continue;
        }
        let txn = db.begin().await?;
        if step != "base" || fresh {
            tracing::info!(step, "applying seed step");
            apply(&txn, step, fresh).await?;
        }
        seed_history::ActiveModel { name: Set(step.into()), applied_at: Set(Utc::now().into()) }.insert(&txn).await?;
        txn.commit().await?;
    }
    Ok(())
}

/// Creates the pages (and their buttons) that don't exist yet, matching menus by path and buttons by
/// code. Returns nothing: roles get new pages through the UI (the admin role sees everything).
pub async fn ensure_pages(txn: &DatabaseTransaction, pages: &[Page]) -> anyhow::Result<()> {
    for p in pages {
        ensure_page(txn, p).await?;
    }
    Ok(())
}

async fn ensure_page(txn: &DatabaseTransaction, p: &Page) -> anyhow::Result<i64> {
    let now = Utc::now();
    let id = match menu::Entity::find().filter(menu::Column::Path.eq(p.path)).one(txn).await? {
        Some(existing) => existing.id,
        None => {
            let parent_id = if p.parent.is_empty() {
                0
            } else {
                menu::Entity::find().filter(menu::Column::Path.eq(p.parent)).one(txn).await?.map_or(0, |m| m.id)
            };
            menu::ActiveModel {
                parent_id: Set(parent_id),
                title: Set(p.title.into()),
                path: Set(p.path.into()),
                component: Set(p.component.map(Into::into)),
                icon: Set(Some(p.icon.into())),
                sort: Set(p.sort),
                hidden: Set(p.hidden),
                permission: Set(None),
                link: Set(p.link.map(Into::into)),
                embed: Set(p.embed),
                created_at: Set(now.into()),
                updated_at: Set(now.into()),
                ..Default::default()
            }
            .insert(txn)
            .await?
            .id
        }
    };
    for (sort, &(title, code)) in (1..).zip(p.buttons) {
        if menu::Entity::find().filter(menu::Column::Permission.eq(code)).one(txn).await?.is_some() {
            continue;
        }
        menu::ActiveModel {
            parent_id: Set(id),
            title: Set(title.into()),
            path: Set(String::new()),
            component: Set(None),
            icon: Set(None),
            sort: Set(sort),
            hidden: Set(false),
            permission: Set(Some(code.into())),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(txn)
        .await?;
    }
    Ok(id)
}

async fn base(txn: &DatabaseTransaction) -> anyhow::Result<()> {
    tracing::info!("empty database: seeding default roles, menus and accounts");
    let now = Utc::now();
    let new_role = |name: &str, code: &str, description: &str| role::ActiveModel {
        name: Set(name.into()),
        code: Set(code.into()),
        description: Set(Some(description.into())),
        created_at: Set(now.into()),
        updated_at: Set(now.into()),
        ..Default::default()
    };
    let admin_role = new_role("Super Admin", ADMIN_ROLE, "Full access to every API").insert(txn).await?;
    let basic_role = new_role("User", "user", "Dashboard and own profile only").insert(txn).await?;

    for p in BASE_PAGES {
        let id = ensure_page(txn, p).await?;
        if BASIC_PAGES.contains(&p.path) {
            role_menu::ActiveModel { role_id: Set(basic_role.id), menu_id: Set(id) }.insert(txn).await?;
        }
    }

    for (username, nickname, role_id) in
        [("admin", "Administrator", admin_role.id), ("demo", "Demo User", basic_role.id)]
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
        .insert(txn)
        .await?;
        user_role::ActiveModel { user_id: Set(u.id), role_id: Set(role_id) }.insert(txn).await?;
    }
    tracing::warn!("default accounts admin/123456 and demo/123456 created; change these passwords");
    Ok(())
}

/// A plugin's pages and seed data, once (recorded as `plugin:<name>`).
pub async fn plugin(db: &DatabaseConnection, plugin: &dyn crate::plugins::Plugin) -> anyhow::Result<()> {
    let step = format!("plugin:{}", plugin.name());
    if seed_history::Entity::find_by_id(step.clone()).one(db).await?.is_some() {
        return Ok(());
    }
    tracing::info!(step, "applying seed step");
    let txn = db.begin().await?;
    ensure_pages(&txn, plugin.pages()).await?;
    plugin.seed(&txn).await?;
    seed_history::ActiveModel { name: Set(step), applied_at: Set(Utc::now().into()) }.insert(&txn).await?;
    txn.commit().await?;
    Ok(())
}
