//! HTTP API. Routes are split into three tiers:
//! public (no token), session (any logged-in user) and protected (checked per role
//! against `sys_apis`). Only the protected tier is offered for permission assignment.

pub mod ai;
pub mod api_tokens;
pub mod apis;
pub mod auth;
pub mod bundle;
pub mod chunked;
pub mod codegen;
pub mod dashboard;
pub mod departments;
pub mod dicts;
pub mod error_logs;
pub mod export_templates;
pub mod exports;
pub mod file_categories;
pub mod files;
pub mod forms;
pub mod health;
pub mod jobs;
pub mod login_logs;
pub mod logs;
pub mod mcp;
pub mod menus;
pub mod notifications;
pub mod params;
pub mod plugins;
pub mod positions;
pub mod queue;
pub mod recover;
pub mod roles;
pub mod setup;
pub mod sysconfig;
pub mod system;
pub mod tenants;
pub mod users;

use axum::middleware::from_fn_with_state;
use sea_orm::sea_query::LikeExpr;
use serde::{Deserialize, Serialize};
use utoipa::{
    IntoParams, Modify, OpenApi, ToSchema,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};
use utoipa_axum::router::OpenApiRouter;

use crate::{
    middleware::{
        auth::require_auth,
        demo, oplog,
        permission::{Owns, invalidate_on_write, require_permission},
    },
    state::{AppState, RouteInfo},
};

#[derive(OpenApi)]
#[openapi(
    info(title = "rusteck API", description = "Rust + shadcn/ui admin scaffold"),
    modifiers(&BearerAuth)
)]
struct ApiDoc;

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).bearer_format("JWT").build()),
        );
    }
}

/// Builds the `/api` router and the OpenAPI document, and lists the protected routes.
pub fn router(state: &AppState) -> (axum::Router<AppState>, utoipa::openapi::OpenApi) {
    let public = auth::public_routes()
        .merge(params::public_routes())
        .merge(setup::public_routes())
        .merge(recover::public_routes())
        .merge(health::public_routes());

    let mut session = OpenApiRouter::new().merge(auth::session_routes());
    let mut plugin_routes = OpenApiRouter::new();
    for plugin in state.plugins.iter() {
        session = session.merge(plugin.session_routes());
        plugin_routes = plugin_routes.merge(plugin.routes());
    }
    let session = session
        .merge(dashboard::routes())
        .merge(dicts::session_routes())
        .merge(files::session_routes())
        .merge(export_templates::session_routes())
        .merge(forms::session_routes())
        .merge(ai::session_routes())
        .merge(notifications::session_routes())
        .merge(exports::session_routes())
        .route_layer(from_fn_with_state(state.clone(), oplog::record))
        .route_layer(from_fn_with_state(state.clone(), demo::guard))
        .route_layer(from_fn_with_state(state.clone(), require_auth));

    // Only writes the auth and permission caches read drop cached entries. Menus, departments
    // and data scope are read from the database per request; tenants, API tokens, sign-in and
    // settings drop what they change in their handlers.
    let owns = |router: OpenApiRouter<AppState>, owns: Owns| {
        router.route_layer(from_fn_with_state((state.clone(), owns), invalidate_on_write))
    };
    let protected = OpenApiRouter::new()
        .merge(owns(users::routes(), Owns::Users))
        .merge(departments::routes())
        .merge(positions::routes())
        .merge(owns(roles::routes(), Owns::Roles))
        .merge(menus::routes())
        .merge(owns(apis::routes(), Owns::Apis))
        .merge(logs::routes())
        .merge(login_logs::routes())
        .merge(error_logs::routes())
        .merge(dicts::routes())
        .merge(params::routes())
        .merge(files::routes())
        .merge(file_categories::routes())
        .merge(jobs::routes())
        .merge(plugins::routes())
        .merge(codegen::routes())
        .merge(sysconfig::routes())
        .merge(chunked::routes())
        .merge(bundle::routes())
        .merge(api_tokens::routes())
        .merge(export_templates::routes())
        .merge(forms::routes())
        .merge(ai::routes())
        .merge(mcp::routes())
        .merge(tenants::routes())
        .merge(notifications::routes())
        .merge(queue::routes())
        .merge(plugin_routes)
        .merge(system::routes())
        .merge(health::routes());
    let protected_routes = collect_routes(&OpenApiRouter::<AppState>::new().nest("/api", protected.clone()));
    let _ = state.protected_routes.set(protected_routes);
    // Layers run bottom-up: auth, then the demo guard, then operation log, then the permission check
    // (cache invalidation, per router above, runs innermost).
    let protected = protected
        .route_layer(from_fn_with_state(state.clone(), require_permission))
        .route_layer(from_fn_with_state(state.clone(), oplog::record))
        .route_layer(from_fn_with_state(state.clone(), demo::guard))
        .route_layer(from_fn_with_state(state.clone(), require_auth));

    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest("/api", public.merge(session).merge(protected))
        .split_for_parts()
}

fn collect_routes(router: &OpenApiRouter<AppState>) -> Vec<RouteInfo> {
    let openapi = router.clone().into_openapi();
    let mut routes = Vec::new();
    for (path, item) in openapi.paths.paths {
        let ops =
            [("GET", item.get), ("POST", item.post), ("PUT", item.put), ("PATCH", item.patch), ("DELETE", item.delete)];
        for (method, op) in ops {
            let Some(op) = op else { continue };
            routes.push(RouteInfo {
                path: path.clone(),
                method: method.to_string(),
                group: op.tags.and_then(|t| t.into_iter().next()).unwrap_or_default(),
                description: op.summary.unwrap_or_default(),
            });
        }
    }
    routes
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// 1-based page number.
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub keyword: Option<String>,
}

impl PageQuery {
    /// (page, page_size), clamped to sane bounds.
    pub fn bounds(&self) -> (u64, u64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }

    /// The keyword as a LIKE pattern matching it anywhere, literally (see [`like_contains`]).
    pub fn keyword(&self) -> Option<LikeExpr> {
        self.keyword.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(like_contains)
    }
}

/// Escape character for LIKE patterns. Not a backslash: Postgres and MySQL treat it as the default
/// escape and MySQL also as a string-literal escape, SQLite as neither; `!` means the same everywhere.
pub const LIKE_ESCAPE: char = '!';

/// `text` with LIKE's wildcards (`%`, `_`) and [`LIKE_ESCAPE`] escaped, so each matches only itself.
pub fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '%' | '_') || c == LIKE_ESCAPE {
            out.push(LIKE_ESCAPE);
        }
        out.push(c);
    }
    out
}

/// A LIKE pattern for values containing `text` literally: `LIKE '%…%' ESCAPE '!'`.
pub fn like_contains(text: &str) -> LikeExpr {
    LikeExpr::new(format!("%{}%", escape_like(text))).escape(LIKE_ESCAPE)
}

/// A LIKE pattern for values starting with `text` literally.
pub fn like_prefix(text: &str) -> LikeExpr {
    LikeExpr::new(format!("{}%", escape_like(text))).escape(LIKE_ESCAPE)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PageData<T> {
    pub list: Vec<T>,
    pub total: u64,
    pub page: u64,
    pub page_size: u64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct IdsBody {
    pub ids: Vec<i64>,
}

#[cfg(test)]
mod tests {
    use sea_orm::{ColumnTrait, DbBackend, EntityTrait, QueryFilter, QueryTrait};

    use super::*;
    use crate::entity::user;

    #[test]
    fn like_wildcards_match_only_themselves() {
        assert_eq!(escape_like("50%_off!"), "50!%!_off!!");
        assert_eq!(escape_like(r"a\b"), r"a\b", "a backslash is an ordinary character");
        let q = PageQuery { keyword: Some("  a_b ".into()), ..Default::default() };
        let sql =
            |backend| user::Entity::find().filter(user::Column::Username.like(q.keyword().unwrap())).build(backend);
        for (backend, quoted) in [
            (DbBackend::Postgres, r#""username" LIKE $1 ESCAPE '!'"#),
            (DbBackend::Sqlite, r#""username" LIKE ? ESCAPE '!'"#),
        ] {
            let stmt = sql(backend);
            assert!(stmt.sql.contains(quoted), "{}", stmt.sql);
            assert_eq!(stmt.values.unwrap().0, vec!["%a!_b%".into()]);
        }
        let stmt = sql(DbBackend::MySql);
        assert!(stmt.sql.contains("`username` LIKE ? ESCAPE '!'"), "{}", stmt.sql);
        let prefix =
            user::Entity::find().filter(user::Column::Username.like(like_prefix("my_book/"))).build(DbBackend::Sqlite);
        assert_eq!(prefix.values.unwrap().0, vec!["my!_book/%".into()]);
    }
}
