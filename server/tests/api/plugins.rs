//! Plugins and the code generator.

use axum::http::{Method, StatusCode};
use rusteck_server::auth::Jwt;
use sea_orm::Database;
use serde_json::{Value, json};

use crate::common::*;

#[tokio::test]
async fn notice_plugin_plugs_into_every_extension_point() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;

    let (_, plugins) = call(&app, Method::GET, "/api/plugins", Some(&admin), None).await;
    let notice = &plugins["data"][0];
    assert_eq!(notice["name"], "notice");
    assert_eq!(notice["jobs"], json!(["notice_expire"]));
    // Its protected routes are registered for permission assignment like any other.
    let (_, apis) = call(&app, Method::GET, "/api/apis?keyword=notice", Some(&admin), None).await;
    assert!(apis["data"]["total"].as_u64().unwrap() >= 4);
    let (_, handlers) = call(&app, Method::GET, "/api/jobs/handlers", Some(&admin), None).await;
    assert!(handlers["data"].as_array().unwrap().iter().any(|h| h["key"] == "notice_expire"));

    // Seeded welcome notice: visible to any signed-in user; managing needs a grant.
    let (status, active) = call(&app, Method::GET, "/api/plugins/notice/active", Some(&demo), None).await;
    assert_eq!((status, active["data"].as_array().unwrap().len()), (StatusCode::OK, 1));
    let (status, _) = call(&app, Method::GET, "/api/plugins/notice/notices", Some(&demo), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let expired = json!({"title": "Old", "content": "", "level": "warning", "published": true, "expires_at": "2020-01-01T00:00:00Z"});
    let (status, _) = call(&app, Method::POST, "/api/plugins/notice/notices", Some(&admin), Some(expired)).await;
    assert_eq!(status, StatusCode::OK);
    let (_, active) = call(&app, Method::GET, "/api/plugins/notice/active", Some(&demo), None).await;
    assert_eq!(active["data"].as_array().unwrap().len(), 1, "expired notices are hidden");

    let job = json!({"name": "expire", "handler": "notice_expire", "cron": "*/5 * * * *", "enabled": false});
    let (_, id) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job)).await;
    let (_, run) = call(&app, Method::POST, &format!("/api/jobs/{}/run", id["data"]), Some(&admin), None).await;
    assert_eq!(run["data"]["message"], "unpublished 1 notices");
}

#[tokio::test]
async fn codegen_previews_writes_and_removes_plugins() {
    let root = std::env::temp_dir().join(format!("rusteck-codegen-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("server/src/plugins")).unwrap();
    let registry = "pub mod notice;\n// codegen:mods\n\nfn installed() {\n    vec![\n        Arc::new(notice::NoticePlugin),\n        // codegen:installed\n    ]\n}\n";
    std::fs::write(root.join("server/src/plugins/mod.rs"), registry).unwrap();
    let db = test_db().await;
    let settings = rusteck_server::Settings { codegen_root: Some(root.clone()), ..Default::default() };
    let app = rusteck_server::build_app_with(db, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;

    let spec = |name: &str, field: &str| {
        json!({"name": name, "title": "图书", "fields": [
            {"name": field, "title": "书名", "kind": "string", "required": true, "searchable": true},
            {"name": "price", "title": "价格", "kind": "float"},
        ]})
    };
    for (bad, why) in [
        (spec("Book", "title"), "name"),
        (spec("book", "type"), "keyword field"),
        (spec("notice", "title"), "installed"),
    ] {
        let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(bad)).await;
        assert!(status.is_client_error(), "{why}");
    }
    let (status, files) =
        call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec("book", "title"))).await;
    assert_eq!(status, StatusCode::OK, "{files}");
    let by_suffix = |files: &Value, end: &str| {
        files["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"].as_str().unwrap().ends_with(end))
            .unwrap()["content"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let module = by_suffix(&files, "mod.rs");
    let service = by_suffix(&files, "service.rs");
    assert!(service.contains("Column::Title.like(&kw)"), "{service}");
    assert!(module.contains("\"图书\""), "{module}");
    let entity = by_suffix(&files, "entity.rs");
    assert!(entity.contains("pub price: Option<f64>") && !entity.contains(" Eq,"), "{entity}");

    // Filters, export and relations.
    let rich = |relation: &str| {
        json!({"name": "book", "title": "图书", "fields": [
            {"name": "title", "title": "书名", "kind": "string", "required": true, "searchable": true},
            {"name": "price", "title": "价格", "kind": "float", "filter": true},
            {"name": "in_stock", "title": "有货", "kind": "bool", "filter": true},
            {"name": "parent_id", "title": "上级", "kind": "big_int", "relation": relation, "filter": true},
            {"name": "released_at", "title": "上架", "kind": "date_time", "filter": true},
        ]})
    };
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(rich("nope"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "relation to an unknown plugin");
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(rich("notice"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "notice has no options endpoint");
    let mut text_filter = rich("book");
    text_filter["fields"][0]["kind"] = json!("text");
    text_filter["fields"][0]["filter"] = json!(true);
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(text_filter)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "long text cannot be a filter");
    let (status, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(rich("book"))).await;
    assert_eq!(status, StatusCode::OK, "{files}");
    let service = by_suffix(&files, "service.rs");
    let dto = by_suffix(&files, "dto.rs");
    for want in [
        "pub price_from: Option<f64>",
        "Column::Price.lte(v)",
        "pub in_stock: Option<bool>",
        "pub parent_id: Option<i64>",
        "Column::ParentId.eq(v)",
        "async fn export(",
        "async fn options(",
        "label: r.title",
    ] {
        let hay = if want.starts_with("pub ") { &dto } else { &service };
        assert!(hay.contains(want), "{want} missing in\n{hay}");
    }
    let page = by_suffix(&files, "index.tsx");
    for want in ["<MoreFilters", "<RelationSelect", "filterParams(filters, [\"released_at\"])", "plugin:book:export"] {
        assert!(page.contains(want), "{want} missing in\n{page}");
    }

    let (status, body) =
        call(&app, Method::POST, "/api/codegen/write", Some(&admin), Some(spec("book", "title"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(root.join("web/src/pages/plugins/book/index.tsx").exists());
    let registry = std::fs::read_to_string(root.join("server/src/plugins/mod.rs")).unwrap();
    assert!(
        registry.contains("pub mod book;\n// codegen:mods") && registry.contains("Arc::new(book::BookPlugin),"),
        "{registry}"
    );
    let (status, _) = call(&app, Method::POST, "/api/codegen/write", Some(&admin), Some(spec("book", "title"))).await;
    assert_eq!(status, StatusCode::CONFLICT, "never overwrites");
    let (_, info) = call(&app, Method::GET, "/api/codegen", Some(&admin), None).await;
    assert_eq!(info["data"]["generated"], json!(["book"]));

    let (status, _) = call(&app, Method::DELETE, "/api/codegen/notice", Some(&admin), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "only generated plugins can be removed");
    let (status, _) = call(&app, Method::DELETE, "/api/codegen/book", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!root.join("server/src/plugins/book").exists());
    assert!(!std::fs::read_to_string(root.join("server/src/plugins/mod.rs")).unwrap().contains("book"));

    // Starting from an existing table.
    let (_, imported) = call(&app, Method::GET, "/api/codegen/tables/plugin_notices", Some(&admin), None).await;
    let spec = &imported["data"]["spec"];
    assert_eq!((spec["name"].as_str(), spec["timestamps"].as_bool()), (Some("notices"), Some(true)));
    let fields: Vec<&str> = spec["fields"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(fields, ["title", "content", "level", "published", "expires_at", "created_by"]);
    let (status, _) = call(&app, Method::GET, "/api/codegen/tables/nope", Some(&admin), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn codegen_templates_can_be_overridden_per_checkout() {
    let root = std::env::temp_dir().join(format!("rusteck-tpl-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&root).unwrap();
    let settings = rusteck_server::Settings { codegen_root: Some(root.clone()), ..Default::default() };
    let app = rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap();
    let admin = login(&app, "admin").await;
    let (_, list) = call(&app, Method::GET, "/api/codegen/templates", Some(&admin), None).await;
    let entity = list["data"].as_array().unwrap().iter().find(|t| t["name"] == "entity.rs.tpl").unwrap().clone();
    assert_eq!(entity["custom"], Value::Null);
    assert_eq!(list["data"].as_array().unwrap().len(), 6);

    // A house header, and the derive line without the `__EQ__` slot.
    let custom = format!("// Generated in house style.\n{}", entity["builtin"].as_str().unwrap().replace("__EQ__", ""));
    let (status, saved) =
        call(&app, Method::PUT, "/api/codegen/templates/entity.rs.tpl", Some(&admin), Some(json!({"content": custom})))
            .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["data"]["missing"], json!(["__EQ__"]));
    assert!(root.join("server/codegen-templates/entity.rs.tpl").exists());

    let spec =
        json!({"name": "book", "title": "图书", "fields": [{"name": "title", "title": "书名", "kind": "string"}]});
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec.clone())).await;
    let entity_file =
        files["data"].as_array().unwrap().iter().find(|f| f["path"].as_str().unwrap().ends_with("entity.rs")).unwrap();
    assert!(entity_file["content"].as_str().unwrap().starts_with("// Generated in house style."));

    let unknown =
        call(&app, Method::PUT, "/api/codegen/templates/evil.sh", Some(&admin), Some(json!({"content": "x"}))).await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    let (_, reset) = call(&app, Method::DELETE, "/api/codegen/templates/entity.rs.tpl", Some(&admin), None).await;
    assert_eq!(reset["data"]["custom"], Value::Null);
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec.clone())).await;
    assert!(!files.to_string().contains("house style"));

    // Extra templates add files, only inside the feature's own folders.
    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/codegen/extra-templates/escape",
        Some(&admin),
        Some(json!({"target": "server/src/lib.rs", "content": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, extras) = call(
        &app,
        Method::PUT,
        "/api/codegen/extra-templates/api-client",
        Some(&admin),
        Some(json!({"target": "web/src/pages/plugins/__NAME__/api.ts", "content": "export const API = '/plugins/__NAME__/items'\n"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{extras}");
    assert_eq!(extras["data"]["list"][0]["id"], "api-client");
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec.clone())).await;
    let api =
        files["data"].as_array().unwrap().iter().find(|f| f["path"] == "web/src/pages/plugins/book/api.ts").unwrap();
    assert_eq!(api["content"], "export const API = '/plugins/book/items'\n");
    let (_, extras) = call(&app, Method::DELETE, "/api/codegen/extra-templates/api-client", Some(&admin), None).await;
    assert_eq!(extras["data"]["list"], json!([]));
    let (_, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec)).await;
    assert_eq!(files["data"].as_array().unwrap().len(), 6);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn plugins_travel_as_packages_between_checkouts() {
    let make_checkout = || {
        let root = std::env::temp_dir().join(format!("rusteck-pkg-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(root.join("server/src/plugins")).unwrap();
        std::fs::write(
            root.join("server/src/plugins/mod.rs"),
            "// codegen:mods\nfn installed() {\n    vec![\n        // codegen:installed\n    ]\n}\n",
        )
        .unwrap();
        root
    };
    let (from, to) = (make_checkout(), make_checkout());
    std::fs::create_dir_all(from.join("server/src/plugins/shop")).unwrap();
    std::fs::write(from.join("server/src/plugins/shop/mod.rs"), "pub struct ShopPlugin;\n").unwrap();
    std::fs::create_dir_all(from.join("web/src/pages/plugins/shop")).unwrap();
    std::fs::write(from.join("web/src/pages/plugins/shop/index.tsx"), "export default 1\n").unwrap();

    let app_on = |root: std::path::PathBuf| async move {
        let settings = rusteck_server::Settings { codegen_root: Some(root), ..Default::default() };
        rusteck_server::build_app_with(test_db().await, Jwt::new("test-secret", 1), settings).await.unwrap()
    };
    let source = app_on(from.clone()).await;
    let admin = login(&source, "admin").await;
    let (status, zip) = raw(&source, Method::GET, "/api/plugins/shop/package", &admin, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(zip.starts_with(b"PK"));

    let target = app_on(to.clone()).await;
    let admin = login(&target, "admin").await;
    let (status, body) = upload(&target, "/api/plugins/import", &admin, "shop.zip", &zip).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["name"], "shop");
    assert_eq!(std::fs::read_to_string(to.join("web/src/pages/plugins/shop/index.tsx")).unwrap(), "export default 1\n");
    let registry = std::fs::read_to_string(to.join("server/src/plugins/mod.rs")).unwrap();
    assert!(registry.contains("pub mod shop;") && registry.contains("Arc::new(shop::ShopPlugin),"), "{registry}");
    // Never twice; and it can be removed like a generated plugin.
    let (status, _) = upload(&target, "/api/plugins/import", &admin, "shop.zip", &zip).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, info) = call(&target, Method::GET, "/api/codegen", Some(&admin), None).await;
    assert!(info["data"]["generated"].as_array().unwrap().contains(&json!("shop")), "{info}");
    for root in [from, to] {
        let _ = std::fs::remove_dir_all(root);
    }
}

/// A plugin that keeps its table in the `reports` database.
struct ReportsPlugin;

#[sea_orm_migration::async_trait::async_trait]
impl rusteck_server::plugins::Plugin for ReportsPlugin {
    fn name(&self) -> &'static str {
        "reports"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn description(&self) -> &'static str {
        "test"
    }
    fn database(&self) -> Option<&'static str> {
        Some("reports")
    }
    async fn migrate(&self, db: &sea_orm::DatabaseConnection) -> anyhow::Result<()> {
        use sea_orm::ConnectionTrait;
        db.execute_unprepared("CREATE TABLE IF NOT EXISTS report_rows (id INTEGER PRIMARY KEY)").await?;
        Ok(())
    }
}

#[tokio::test]
async fn plugins_and_generated_code_can_use_another_database() {
    use sea_orm::ConnectionTrait;
    let plugins =
        || -> Vec<std::sync::Arc<dyn rusteck_server::plugins::Plugin>> { vec![std::sync::Arc::new(ReportsPlugin)] };
    // Without the database it names, the server refuses to start.
    let settings = rusteck_server::Settings { plugins: plugins(), ..Default::default() };
    let err = rusteck_server::build_app_with(test_db().await, Jwt::new("t", 1), settings).await.err().unwrap();
    assert!(err.to_string().contains("DATABASE_URL_REPORTS"), "{err}");

    let reports = Database::connect("sqlite::memory:").await.unwrap();
    let main = test_db().await;
    let settings = rusteck_server::Settings {
        plugins: plugins(),
        databases: [("reports".to_owned(), reports.clone())].into(),
        ..Default::default()
    };
    let app = rusteck_server::build_app_with(main.clone(), Jwt::new("t", 1), settings).await.unwrap();
    assert!(reports.execute_unprepared("SELECT * FROM report_rows").await.is_ok(), "table in the reports database");
    assert!(main.execute_unprepared("SELECT * FROM report_rows").await.is_err(), "not in the main one");

    let admin = login(&app, "admin").await;
    let (_, info) = call(&app, Method::GET, "/api/codegen", Some(&admin), None).await;
    assert_eq!(info["data"]["databases"], json!(["reports"]));
    let (_, tables) = call(&app, Method::GET, "/api/codegen/tables?database=reports", Some(&admin), None).await;
    assert_eq!(tables["data"], json!(["report_rows"]));
    let spec = |db: &str| json!({"name": "sale", "title": "Sales", "database": db, "fields": [{"name": "amount", "title": "Amount", "kind": "int"}]});
    let (status, _) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec("nowhere"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, files) = call(&app, Method::POST, "/api/codegen/preview", Some(&admin), Some(spec("reports"))).await;
    assert_eq!(status, StatusCode::OK, "{files}");
    let module =
        files["data"].as_array().unwrap().iter().find(|f| f["path"].as_str().unwrap().ends_with("mod.rs")).unwrap();
    let service =
        files["data"].as_array().unwrap().iter().find(|f| f["path"].as_str().unwrap().ends_with("service.rs")).unwrap();
    let module = module["content"].as_str().unwrap();
    let service = service["content"].as_str().unwrap();
    assert!(module.contains("Some(\"reports\")"), "{module}");
    assert!(service.contains("state.db_for(\"reports\")"), "{service}");
    assert!(!service.contains("&state.db)"), "{service}");
}
