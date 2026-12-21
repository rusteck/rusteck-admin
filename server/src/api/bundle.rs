//! Configuration bundles: menus, dictionaries and parameters as one JSON file, to carry a setup
//! from one environment to another (development → staging → production). Import merges: it adds
//! and updates, and never deletes.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Response},
};
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel, QueryFilter, QueryOrder, Set,
    TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    entity::{dict, dict_item, menu, param},
    error::{ApiResult, AppError, ok},
    state::AppState,
};

const FORMAT: &str = "rusteck-bundle";
/// Parameters that describe this installation, not its configuration.
const LOCAL_PARAMS: &[&str] = &["system.initialized"];

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(export)).routes(routes!(import))
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct Bundle {
    /// Always `rusteck-bundle`.
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub exported_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menus: Option<Vec<MenuEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dicts: Option<Vec<DictEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Vec<ParamEntry>>,
}

/// A menu entry; `key` and `parent` tie entries together across databases.
#[derive(Serialize, Deserialize, ToSchema)]
pub struct MenuEntry {
    pub key: String,
    /// Key of the parent entry; empty at the top.
    pub parent: String,
    pub title: String,
    pub path: String,
    pub component: Option<String>,
    pub icon: Option<String>,
    pub sort: i32,
    pub hidden: bool,
    pub permission: Option<String>,
    #[serde(default)]
    pub keep_alive: bool,
    pub link: Option<String>,
    #[serde(default)]
    pub embed: bool,
    pub query: Option<String>,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct DictEntry {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub enabled: bool,
    pub items: Vec<DictItemEntry>,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct DictItemEntry {
    pub label: String,
    pub value: String,
    pub color: Option<String>,
    pub sort: i32,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct ParamEntry {
    pub key: String,
    pub name: String,
    pub value: String,
    pub description: Option<String>,
    pub public: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// Comma-separated: `menus`, `dicts`, `params`. Default: all.
    pub parts: Option<String>,
}

/// How a menu is recognised in another database: its route, else its button code.
fn menu_key(m: &menu::Model, parent: &str) -> String {
    if !m.path.is_empty() {
        format!("path:{}", m.path)
    } else if let Some(code) = m.permission.as_deref().filter(|c| !c.is_empty()) {
        format!("perm:{code}")
    } else {
        format!("title:{parent}/{}", m.title)
    }
}

async fn export_menus(state: &AppState) -> Result<Vec<MenuEntry>, AppError> {
    let all =
        menu::Entity::find().order_by_asc(menu::Column::Sort).order_by_asc(menu::Column::Id).all(&state.db).await?;
    // Parents before children, so an import can link each entry as it goes.
    let mut out = Vec::with_capacity(all.len());
    let mut keys: HashMap<i64, String> = HashMap::new();
    let mut level: Vec<i64> = vec![0];
    while !level.is_empty() {
        let mut next = Vec::new();
        for parent_id in level {
            let parent = keys.get(&parent_id).cloned().unwrap_or_default();
            for m in all.iter().filter(|m| m.parent_id == parent_id) {
                let key = menu_key(m, &parent);
                keys.insert(m.id, key.clone());
                next.push(m.id);
                out.push(MenuEntry {
                    key,
                    parent: parent.clone(),
                    title: m.title.clone(),
                    path: m.path.clone(),
                    component: m.component.clone(),
                    icon: m.icon.clone(),
                    sort: m.sort,
                    hidden: m.hidden,
                    permission: m.permission.clone(),
                    keep_alive: m.keep_alive,
                    link: m.link.clone(),
                    embed: m.embed,
                    query: m.query.clone(),
                });
            }
        }
        level = next;
    }
    Ok(out)
}

async fn export_dicts(state: &AppState) -> Result<Vec<DictEntry>, AppError> {
    let dicts = dict::Entity::find().order_by_asc(dict::Column::Code).all(&state.db).await?;
    let items = dict_item::Entity::find().order_by_asc(dict_item::Column::Sort).all(&state.db).await?;
    Ok(dicts
        .into_iter()
        .map(|d| DictEntry {
            items: items
                .iter()
                .filter(|i| i.dict_id == d.id)
                .map(|i| DictItemEntry {
                    label: i.label.clone(),
                    value: i.value.clone(),
                    color: i.color.clone(),
                    sort: i.sort,
                    enabled: i.enabled,
                })
                .collect(),
            code: d.code,
            name: d.name,
            description: d.description,
            enabled: d.enabled,
        })
        .collect())
}

async fn export_params(state: &AppState) -> Result<Vec<ParamEntry>, AppError> {
    let params = param::Entity::find().order_by_asc(param::Column::Key).all(&state.db).await?;
    Ok(params
        .into_iter()
        .filter(|p| !LOCAL_PARAMS.contains(&p.key.as_str()))
        .map(|p| ParamEntry { key: p.key, name: p.name, value: p.value, description: p.description, public: p.public })
        .collect())
}

/// Export configuration (.json)
#[utoipa::path(get, path = "/system/bundle", tag = "system", params(ExportQuery), security(("bearer" = [])),
    responses((status = 200, body = Bundle)))]
async fn export(State(state): State<AppState>, Query(q): Query<ExportQuery>) -> Result<Response, AppError> {
    let parts = q.parts.unwrap_or_else(|| "menus,dicts,params".into());
    let want = |p: &str| parts.split(',').any(|x| x.trim() == p);
    let now = Utc::now();
    let bundle = Bundle {
        format: FORMAT.into(),
        version: 1,
        exported_at: now.to_rfc3339(),
        menus: if want("menus") { Some(export_menus(&state).await?) } else { None },
        dicts: if want("dicts") { Some(export_dicts(&state).await?) } else { None },
        params: if want("params") { Some(export_params(&state).await?) } else { None },
    };
    let body = serde_json::to_vec_pretty(&bundle).map_err(AppError::internal)?;
    let name = format!("rusteck-config-{}.json", now.format("%Y%m%d-%H%M%S"));
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        body,
    )
        .into_response())
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImportQuery {
    /// Report what would change without changing anything.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Default, Serialize, ToSchema)]
pub struct Counts {
    pub created: u32,
    pub updated: u32,
    pub unchanged: u32,
    /// Entries whose parent is not in the bundle or the database.
    pub skipped: u32,
}

#[derive(Default, Serialize, ToSchema)]
pub struct ImportReport {
    pub dry_run: bool,
    pub menus: Counts,
    pub dicts: Counts,
    pub dict_items: Counts,
    pub params: Counts,
}

async fn import_menus(txn: &DatabaseTransaction, entries: &[MenuEntry], c: &mut Counts) -> Result<(), AppError> {
    let existing = menu::Entity::find().order_by_asc(menu::Column::Id).all(txn).await?;
    // Keys of what is already here, computed the same way an export does.
    let mut ids: HashMap<String, i64> = HashMap::new();
    let by_id: HashMap<i64, &menu::Model> = existing.iter().map(|m| (m.id, m)).collect();
    let mut pending: Vec<&menu::Model> = existing.iter().collect();
    let mut keys: HashMap<i64, String> = HashMap::from([(0, String::new())]);
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|m| match keys.get(&m.parent_id).cloned() {
            Some(parent) => {
                let key = menu_key(m, &parent);
                keys.insert(m.id, key.clone());
                ids.entry(key).or_insert(m.id);
                false
            }
            None => true,
        });
        if pending.len() == before {
            break; // orphans
        }
    }
    let now = Utc::now();
    for e in entries {
        let parent_id = if e.parent.is_empty() { Some(0) } else { ids.get(&e.parent).copied() };
        let Some(parent_id) = parent_id else {
            c.skipped += 1;
            continue;
        };
        let same = |m: &menu::Model| {
            m.parent_id == parent_id
                && m.title == e.title
                && m.path == e.path
                && m.component == e.component
                && m.icon == e.icon
                && m.sort == e.sort
                && m.hidden == e.hidden
                && m.permission == e.permission
                && m.keep_alive == e.keep_alive
                && m.link == e.link
                && m.embed == e.embed
                && m.query == e.query
        };
        match ids.get(&e.key).and_then(|id| by_id.get(id)).copied() {
            Some(m) if same(m) => c.unchanged += 1,
            Some(m) => {
                let mut am = m.clone().into_active_model();
                am.parent_id = Set(parent_id);
                am.title = Set(e.title.clone());
                am.path = Set(e.path.clone());
                am.component = Set(e.component.clone());
                am.icon = Set(e.icon.clone());
                am.sort = Set(e.sort);
                am.hidden = Set(e.hidden);
                am.permission = Set(e.permission.clone());
                am.keep_alive = Set(e.keep_alive);
                am.link = Set(e.link.clone());
                am.embed = Set(e.embed);
                am.query = Set(e.query.clone());
                am.updated_at = Set(now.into());
                am.update(txn).await?;
                c.updated += 1;
            }
            None => {
                let created = menu::ActiveModel {
                    parent_id: Set(parent_id),
                    title: Set(e.title.clone()),
                    path: Set(e.path.clone()),
                    component: Set(e.component.clone()),
                    icon: Set(e.icon.clone()),
                    sort: Set(e.sort),
                    hidden: Set(e.hidden),
                    permission: Set(e.permission.clone()),
                    keep_alive: Set(e.keep_alive),
                    link: Set(e.link.clone()),
                    embed: Set(e.embed),
                    query: Set(e.query.clone()),
                    created_at: Set(now.into()),
                    updated_at: Set(now.into()),
                    ..Default::default()
                }
                .insert(txn)
                .await?;
                ids.insert(e.key.clone(), created.id);
                c.created += 1;
            }
        }
    }
    Ok(())
}

async fn import_dicts(
    txn: &DatabaseTransaction,
    entries: &[DictEntry],
    report: &mut ImportReport,
) -> Result<(), AppError> {
    let now = Utc::now();
    for e in entries {
        let found = dict::Entity::find().filter(dict::Column::Code.eq(&e.code)).one(txn).await?;
        let dict_id = match found {
            Some(d) if d.name == e.name && d.description == e.description && d.enabled == e.enabled => {
                report.dicts.unchanged += 1;
                d.id
            }
            Some(d) => {
                let mut am = d.into_active_model();
                am.name = Set(e.name.clone());
                am.description = Set(e.description.clone());
                am.enabled = Set(e.enabled);
                am.updated_at = Set(now.into());
                report.dicts.updated += 1;
                am.update(txn).await?.id
            }
            None => {
                report.dicts.created += 1;
                dict::ActiveModel {
                    code: Set(e.code.clone()),
                    name: Set(e.name.clone()),
                    description: Set(e.description.clone()),
                    enabled: Set(e.enabled),
                    created_at: Set(now.into()),
                    updated_at: Set(now.into()),
                    ..Default::default()
                }
                .insert(txn)
                .await?
                .id
            }
        };
        let items = dict_item::Entity::find().filter(dict_item::Column::DictId.eq(dict_id)).all(txn).await?;
        for i in &e.items {
            match items.iter().find(|x| x.value == i.value) {
                Some(x) if x.label == i.label && x.color == i.color && x.sort == i.sort && x.enabled == i.enabled => {
                    report.dict_items.unchanged += 1
                }
                Some(x) => {
                    let mut am = x.clone().into_active_model();
                    am.label = Set(i.label.clone());
                    am.color = Set(i.color.clone());
                    am.sort = Set(i.sort);
                    am.enabled = Set(i.enabled);
                    am.updated_at = Set(now.into());
                    am.update(txn).await?;
                    report.dict_items.updated += 1;
                }
                None => {
                    dict_item::ActiveModel {
                        dict_id: Set(dict_id),
                        label: Set(i.label.clone()),
                        value: Set(i.value.clone()),
                        color: Set(i.color.clone()),
                        sort: Set(i.sort),
                        enabled: Set(i.enabled),
                        created_at: Set(now.into()),
                        updated_at: Set(now.into()),
                        ..Default::default()
                    }
                    .insert(txn)
                    .await?;
                    report.dict_items.created += 1;
                }
            }
        }
    }
    Ok(())
}

async fn import_params(txn: &DatabaseTransaction, entries: &[ParamEntry], c: &mut Counts) -> Result<(), AppError> {
    let now = Utc::now();
    for e in entries {
        if LOCAL_PARAMS.contains(&e.key.as_str()) {
            c.skipped += 1;
            continue;
        }
        match param::Entity::find().filter(param::Column::Key.eq(&e.key)).one(txn).await? {
            Some(p)
                if p.name == e.name && p.value == e.value && p.description == e.description && p.public == e.public =>
            {
                c.unchanged += 1
            }
            Some(p) => {
                let mut am = p.into_active_model();
                am.name = Set(e.name.clone());
                am.value = Set(e.value.clone());
                am.description = Set(e.description.clone());
                am.public = Set(e.public);
                am.updated_at = Set(now.into());
                am.update(txn).await?;
                c.updated += 1;
            }
            None => {
                param::ActiveModel {
                    key: Set(e.key.clone()),
                    name: Set(e.name.clone()),
                    value: Set(e.value.clone()),
                    description: Set(e.description.clone()),
                    public: Set(e.public),
                    created_at: Set(now.into()),
                    updated_at: Set(now.into()),
                    ..Default::default()
                }
                .insert(txn)
                .await?;
                c.created += 1;
            }
        }
    }
    Ok(())
}

/// Import configuration: adds and updates, never deletes
#[utoipa::path(post, path = "/system/bundle", tag = "system", params(ImportQuery), request_body = Bundle,
    security(("bearer" = [])), responses((status = 200, body = ImportReport)))]
async fn import(
    State(state): State<AppState>,
    Query(q): Query<ImportQuery>,
    Json(bundle): Json<Bundle>,
) -> ApiResult<ImportReport> {
    if bundle.format != FORMAT || bundle.version != 1 {
        return Err(AppError::bad_request("not a rusteck configuration file (version 1)"));
    }
    // System Settings travel as a parameter; refuse values the settings page would refuse.
    let settings = bundle.params.iter().flatten().find(|p| p.key == super::sysconfig::KEY);
    if let Some(p) = settings {
        super::sysconfig::check(&p.value).map_err(|e| AppError::bad_request(format!("system settings: {e}")))?;
    }
    let mut report = ImportReport { dry_run: q.dry_run, ..Default::default() };
    let txn = state.db.begin().await?;
    if let Some(menus) = &bundle.menus {
        import_menus(&txn, menus, &mut report.menus).await?;
    }
    if let Some(dicts) = &bundle.dicts {
        import_dicts(&txn, dicts, &mut report).await?;
    }
    if let Some(params) = &bundle.params {
        import_params(&txn, params, &mut report.params).await?;
    }
    if q.dry_run {
        txn.rollback().await?;
    } else {
        txn.commit().await?;
        state.cache.invalidate();
        // Apply imported settings now, here and on other instances, as the settings page does.
        if settings.is_some() {
            super::sysconfig::load(&state).await?;
            state.kv.publish(crate::kv::Event::Settings);
        }
    }
    ok(report)
}
