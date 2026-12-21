//! rusteck server: an admin back end with RBAC, dynamic menus and per-route API permissions.

pub mod ai;
pub mod api;
pub mod auth;
pub mod client;
pub mod codegen;
pub mod config;
pub mod dbsetup;
pub mod entity;
pub mod error;
pub mod excel;
pub mod jobs;
pub mod kv;
pub mod mail;
pub mod middleware;
pub mod migration;
pub mod modules;
pub mod notify;
pub mod plugins;
pub mod queue;
pub mod scope;
pub mod security;
pub mod seed;
pub mod state;
pub mod storage;
pub mod web;

/// Compatibility: prefer `crate::scope::{tenant, datascope, query}` in new code.
pub use scope::{datascope, tenant};

use std::sync::{Arc, OnceLock};

use axum::{
    Router,
    http::{HeaderValue, header},
    routing::{any, get},
};
use sea_orm::DatabaseConnection;
use sea_orm_migration::MigratorTrait;
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};
use utoipa_swagger_ui::SwaggerUi;

use crate::{
    auth::Jwt,
    security::{Caches, Security},
    state::AppState,
    storage::Storage,
};

/// Runtime options beyond the database and token signer.
#[derive(Clone, Debug)]
pub struct Settings {
    pub security: Security,
    pub storage: Storage,
    /// Run due jobs from `sys_jobs` in the background. Off in tests.
    pub scheduler: bool,
    /// Background tasks this instance runs at a time; 0 leaves them to other instances.
    pub queue_workers: usize,
    pub plugins: Vec<Arc<dyn plugins::Plugin>>,
    /// Repository root the code generator writes into; `None` keeps it read-only (preview only).
    pub codegen_root: Option<std::path::PathBuf>,
    /// Outgoing mail; `None` turns off what needs it (password reset).
    pub mailer: Option<Arc<mail::Mailer>>,
    /// A public demo: the login page shows the demo accounts, and writes that would lock other
    /// visitors out or reach outside the server are refused (see [`middleware::demo`]).
    pub demo: bool,
    /// Accounts published on a demo's login page (`DEMO_ACCOUNTS`); they can't be changed there.
    pub demo_accounts: Vec<state::DemoAccount>,
    /// Required by the first-run wizard. `None` lets whoever opens the site first finish setup.
    pub setup_token: Option<String>,
    /// Redis for state shared between instances (`REDIS_URL`); `None` keeps it in memory.
    pub redis_url: Option<String>,
    /// Reverse proxies whose `X-Forwarded-For` is believed (`TRUSTED_PROXIES`); empty: none.
    pub trusted_proxies: client::TrustedProxies,
    /// More databases by alias (`DATABASE_URL_<ALIAS>`), for plugins that keep their data apart.
    pub databases: std::collections::BTreeMap<String, DatabaseConnection>,
    /// The AI model behind "generate with AI"; `None` hides those buttons.
    pub ai: Option<Arc<ai::Ai>>,
    /// Tests only: mark first-run setup done after seed so login works without the wizard.
    pub complete_setup: bool,
}

impl std::fmt::Debug for dyn plugins::Plugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            security: Security::default(),
            storage: Storage::default(),
            scheduler: false,
            queue_workers: 2,
            plugins: plugins::installed(),
            codegen_root: None,
            mailer: None,
            ai: None,
            demo: false,
            demo_accounts: Vec::new(),
            setup_token: None,
            redis_url: None,
            trusted_proxies: client::TrustedProxies::default(),
            databases: Default::default(),
            complete_setup: false,
        }
    }
}

/// Migrates and seeds `db`, registers routes in `sys_apis`, and returns the app
/// (API + Swagger UI) without static files or tracing layers.
pub async fn build_app(db: DatabaseConnection, jwt: Jwt) -> anyhow::Result<Router> {
    build_app_with(db, jwt, Settings::default()).await
}

/// [`build_app`] with explicit settings.
pub async fn build_app_with(db: DatabaseConnection, jwt: Jwt, settings: Settings) -> anyhow::Result<Router> {
    let Settings {
        security,
        storage,
        scheduler,
        queue_workers,
        plugins,
        codegen_root,
        setup_token,
        mailer,
        demo,
        demo_accounts,
        redis_url,
        trusted_proxies,
        databases,
        ai,
        complete_setup,
    } = settings;
    if let Some(warning) = codegen::write_warning(codegen_root.as_deref()) {
        tracing::warn!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
        tracing::warn!("!!! {warning}");
        tracing::warn!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
    }
    migration::Migrator::up(&db, None).await?;
    seed::run(&db).await?;
    if complete_setup {
        use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};
        entity::param::Entity::update_many()
            .col_expr(entity::param::Column::Value, Expr::value("true"))
            .filter(entity::param::Column::Key.eq(api::setup::INITIALIZED))
            .exec(&db)
            .await?;
    }
    for plugin in &plugins {
        // Its tables go to its own database; its menus always to the main one.
        let target = match plugin.database() {
            Some(alias) => databases.get(alias).ok_or_else(|| {
                anyhow::anyhow!(
                    "plugin {} keeps its data in database {alias}: set DATABASE_URL_{}",
                    plugin.name(),
                    alias.to_ascii_uppercase()
                )
            })?,
            None => &db,
        };
        plugin.migrate(target).await?;
        seed::plugin(&db, plugin.as_ref()).await?;
    }
    if api::params::get(&db, api::setup::INITIALIZED).await?.as_deref() == Some("false") {
        match &setup_token {
            Some(token) => {
                tracing::warn!("first-run setup is pending: open {} to finish it", api::setup::setup_link(token))
            }
            None => tracing::warn!(
                "first-run setup is pending and needs no token: whoever opens /setup first gets the admin account"
            ),
        }
    }
    let mut registry = jobs::Registry::with_builtins();
    let mut queue = queue::Queue::with_builtins();
    for plugin in &plugins {
        for handler in plugin.jobs() {
            registry.add(handler);
        }
        for task in plugin.tasks() {
            queue.add(task);
        }
    }

    let kv = Arc::new(match &redis_url {
        Some(url) => {
            let kv = kv::Kv::redis(url).await.map_err(|e| anyhow::anyhow!("cannot connect to REDIS_URL: {e}"))?;
            tracing::info!("sharing captchas, login failures and cache events through Redis");
            kv
        }
        None => kv::Kv::memory(),
    });
    let cache = Arc::new(Caches::new(kv.clone()));
    let setup_pending = api::setup::pending(&db).await?;
    let state = AppState {
        db,
        databases: Arc::new(databases),
        jwt: Arc::new(jwt),
        protected_routes: Arc::new(OnceLock::new()),
        security: Arc::new(std::sync::RwLock::new(security)),
        cache,
        kv: kv.clone(),
        storage: Arc::new(storage),
        jobs: Arc::new(registry),
        queue: Arc::new(queue),
        hub: Arc::default(),
        plugins: Arc::new(plugins),
        codegen_root: codegen_root.map(Arc::new),
        setup_token: setup_token.map(Arc::from),
        setup_pending: Arc::new(std::sync::atomic::AtomicBool::new(setup_pending)),
        mailer,
        demo,
        demo_accounts: Arc::new(if demo { demo_accounts } else { Vec::new() }),
        ai,
        app: Arc::new(OnceLock::new()),
    };
    api::sysconfig::load(&state).await?;
    // Changes made through another instance.
    let listener = state.clone();
    kv.listen(move |event| match event {
        kv::Event::Invalidate(stale) => listener.cache.invalidate_local(stale),
        kv::Event::Notify(user) => listener.hub.tell(user),
        kv::Event::Settings => {
            let state = listener.clone();
            tokio::spawn(async move {
                if let Err(e) = api::sysconfig::load(&state).await {
                    tracing::warn!(error = %e, "could not reload system settings");
                }
            });
        }
    });
    if scheduler {
        jobs::spawn(state.clone());
    }
    let local_uploads = state.storage.local_dir().map(ServeDir::new);
    api::health::touch_start_time();
    let (api_router, openapi) = api::router(&state);
    let routes = state.protected_routes.get().map(Vec::as_slice).unwrap_or_default();
    let added = api::apis::sync_routes(&state.db, routes).await?;
    if added > 0 {
        tracing::info!(added, "registered new API routes");
    }
    seed::grants(&state.db).await?;
    // Uploads: only allow-listed, inert types are stored; nosniff keeps browsers from guessing.
    let upload_headers = tower::ServiceBuilder::new()
        .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; img-src 'self'; media-src 'self'; sandbox"),
        ));
    let uploads: Router<AppState> = match local_uploads {
        Some(dir) => Router::new().fallback_service(dir),
        // Buckets are read through the server unless they have a public URL.
        None => Router::new().route("/{*key}", get(storage::serve)),
    };
    // Outermost: a panic anywhere becomes a 500, and every 500 is recorded.
    let api_router = api_router
        .layer(axum::middleware::from_fn(middleware::request_id::assign))
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(middleware::errlog::panic_response))
        .layer(axum::middleware::from_fn_with_state(state.clone(), middleware::errlog::record));
    let app_state = state.clone();
    let app: Router = Router::new()
        .merge(api_router)
        // Unknown API paths get a JSON 404 rather than the SPA's index.html.
        .route("/api/{*rest}", any(|| async { error::AppError::not_found("api") }))
        .merge(swagger_ui(openapi))
        .nest(storage::PUBLIC_PREFIX, uploads.layer(upload_headers))
        .with_state(state)
        // JSON and files are never to be sniffed into something else (uploads set it already).
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        // Read by `ClientInfo`: logs and login limits resolve the client address the same way.
        .layer(axum::Extension(Arc::new(trusted_proxies)));
    // The MCP endpoint and background exports call the API through the same router, checks and all.
    let _ = app_state.app.set(app.clone());
    // Last: tasks may call the app.
    queue::spawn(app_state, queue_workers);
    Ok(app)
}

/// Swagger UI and its OpenAPI document, with a policy loose enough for the Swagger bundle
/// (the front end's stricter one is in [`web`]).
fn swagger_ui(openapi: utoipa::openapi::OpenApi) -> Router<AppState> {
    let ui: Router<AppState> = SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", openapi).into();
    ui.layer(SetResponseHeaderLayer::overriding(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(web::SWAGGER_CSP),
    ))
    .layer(SetResponseHeaderLayer::overriding(header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN")))
    .layer(SetResponseHeaderLayer::overriding(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    ))
    .layer(SetResponseHeaderLayer::overriding(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(web::PERMISSIONS_POLICY),
    ))
}
