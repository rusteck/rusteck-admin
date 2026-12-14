//! Login hardening and the in-memory caches the auth and permission layers read on every request.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use moka::sync::Cache;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use crate::{
    entity::{api, jwt_blacklist, role, role_api, user, user_role},
    middleware::auth::ADMIN_ROLE,
};

/// Login rules; see `Config` for the environment variables behind them.
#[derive(Clone, Debug)]
pub struct Security {
    /// Ask for a captcha after this many failed logins of a username (0 = always, `None` = never).
    pub captcha_after_failures: Option<u32>,
    /// Lock a username for [`Security::lockout`] after this many failures (0 = never).
    pub max_login_failures: u32,
    pub lockout: Duration,
    /// A new login ends the user's other sessions.
    pub single_login: bool,
}

impl Default for Security {
    fn default() -> Self {
        Self {
            captcha_after_failures: Some(3),
            max_login_failures: 10,
            lockout: Duration::from_secs(15 * 60),
            single_login: false,
        }
    }
}

/// What the auth layer needs to know about a user, cached by user id.
#[derive(Clone, Debug)]
pub struct AuthEntry {
    pub username: String,
    pub enabled: bool,
    pub token_version: i32,
    /// Roles in effect: the active role when one is set, otherwise every role held.
    pub role_ids: Vec<i64>,
    /// Every role the user holds.
    pub all_role_ids: Vec<i64>,
    pub active_role_id: Option<i64>,
    pub is_admin: bool,
}

/// `(method, route template)` → API id, and role → granted API ids.
#[derive(Debug, Default)]
pub struct PermIndex {
    apis: HashMap<(String, String), i64>,
    grants: HashMap<i64, HashSet<i64>>,
}

impl PermIndex {
    pub fn allows(&self, role_ids: &[i64], method: &str, path: &str) -> bool {
        let Some(api) = self.apis.get(&(method.to_owned(), path.to_owned())) else { return false };
        role_ids.iter().any(|r| self.grants.get(r).is_some_and(|g| g.contains(api)))
    }
}

/// Short-lived caches. Entries live at most a minute, and every successful write request through
/// the API clears the auth and permission caches, so a change applies on the next request here
/// (and within a minute on other instances).
pub struct Caches {
    auth: Cache<i64, AuthEntry>,
    perms: Cache<(), Arc<PermIndex>>,
    revoked: Cache<String, bool>,
    /// Captcha id → expected answer.
    pub captchas: Cache<String, String>,
    /// Lower-cased username → failed logins in the current window.
    pub login_failures: Cache<String, u32>,
}

impl Caches {
    pub fn new(security: &Security) -> Self {
        let ttl = Duration::from_secs(60);
        Self {
            auth: Cache::builder().max_capacity(10_000).time_to_live(ttl).build(),
            perms: Cache::builder().max_capacity(1).time_to_live(ttl).build(),
            revoked: Cache::builder().max_capacity(100_000).time_to_live(ttl).build(),
            captchas: Cache::builder().max_capacity(100_000).time_to_live(Duration::from_secs(300)).build(),
            login_failures: Cache::builder().max_capacity(100_000).time_to_live(security.lockout).build(),
        }
    }

    /// Drops cached users and permissions after anything changed them.
    pub fn invalidate(&self) {
        self.auth.invalidate_all();
        self.perms.invalidate_all();
    }

    pub async fn auth_entry(&self, db: &DatabaseConnection, user_id: i64) -> Result<Option<AuthEntry>, sea_orm::DbErr> {
        if let Some(hit) = self.auth.get(&user_id) {
            return Ok(Some(hit));
        }
        let Some(u) = user::Entity::find_by_id(user_id).one(db).await? else { return Ok(None) };
        let all_role_ids: Vec<i64> = user_role::Entity::find()
            .filter(user_role::Column::UserId.eq(u.id))
            .all(db)
            .await?
            .into_iter()
            .map(|r| r.role_id)
            .collect();
        let active_role_id = u.active_role_id.filter(|r| all_role_ids.contains(r));
        let role_ids = active_role_id.map_or_else(|| all_role_ids.clone(), |r| vec![r]);
        let is_admin = !role_ids.is_empty()
            && role::Entity::find()
                .filter(role::Column::Id.is_in(role_ids.clone()))
                .filter(role::Column::Code.eq(ADMIN_ROLE))
                .one(db)
                .await?
                .is_some();
        let entry = AuthEntry {
            username: u.username,
            enabled: u.enabled,
            token_version: u.token_version,
            role_ids,
            all_role_ids,
            active_role_id,
            is_admin,
        };
        self.auth.insert(user_id, entry.clone());
        Ok(Some(entry))
    }

    pub async fn perm_index(&self, db: &DatabaseConnection) -> Result<Arc<PermIndex>, sea_orm::DbErr> {
        if let Some(hit) = self.perms.get(&()) {
            return Ok(hit);
        }
        let mut index = PermIndex::default();
        for a in api::Entity::find().all(db).await? {
            index.apis.insert((a.method, a.path), a.id);
        }
        for g in role_api::Entity::find().all(db).await? {
            index.grants.entry(g.role_id).or_default().insert(g.api_id);
        }
        let index = Arc::new(index);
        self.perms.insert((), index.clone());
        Ok(index)
    }

    pub async fn is_revoked(&self, db: &DatabaseConnection, jti: &str) -> Result<bool, sea_orm::DbErr> {
        if let Some(hit) = self.revoked.get(jti) {
            return Ok(hit);
        }
        let revoked = jwt_blacklist::Entity::find_by_id(jti.to_owned()).one(db).await?.is_some();
        self.revoked.insert(jti.to_owned(), revoked);
        Ok(revoked)
    }

    pub fn mark_revoked(&self, jti: &str) {
        self.revoked.insert(jti.to_owned(), true);
    }
}
