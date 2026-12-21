//! Login hardening and the in-memory caches the auth and permission layers read on every request.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use moka::sync::Cache;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use crate::{
    entity::{api, api_token, jwt_blacklist, role, role_api, user, user_role},
    kv::{Event, Kv},
    middleware::auth::ADMIN_ROLE,
};

/// Login rules; see `Config` for the environment variables behind them.
#[derive(Clone, Debug)]
pub struct Security {
    /// Ask for a captcha after this many failed logins of a username (0 = always, `None` = never).
    pub captcha_after_failures: Option<u32>,
    /// Lock a username for [`Security::lockout`] after this many failures (0 = never).
    pub max_login_failures: u32,
    /// Refuse logins from one address (see `ClientInfo::limit_key`) for [`Security::lockout`] after
    /// this many failures across all usernames (0 = never). Bounds guessing and how many accounts
    /// one address can lock.
    pub max_ip_login_failures: u32,
    pub lockout: Duration,
    /// A new login ends the user's other sessions.
    pub single_login: bool,
}

impl Default for Security {
    fn default() -> Self {
        Self {
            captcha_after_failures: Some(3),
            max_login_failures: 10,
            max_ip_login_failures: 50,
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
    pub tenant_id: i64,
    /// The tenant can't be used (disabled, gone, expired): why.
    pub tenant_blocked: Option<&'static str>,
    /// When the tenant expires (Unix seconds).
    pub tenant_until: Option<i64>,
}

/// `(method, route template)` → API id, and role → granted API ids.
#[derive(Debug, Default)]
pub struct PermIndex {
    apis: HashMap<(String, String), i64>,
    grants: HashMap<i64, HashSet<i64>>,
}

impl PermIndex {
    /// The id a route is registered under in `sys_apis`.
    pub fn api_id(&self, method: &str, path: &str) -> Option<i64> {
        self.apis.get(&(method.to_owned(), path.to_owned())).copied()
    }

    pub fn allows(&self, role_ids: &[i64], method: &str, path: &str) -> bool {
        let Some(api) = self.apis.get(&(method.to_owned(), path.to_owned())) else { return false };
        role_ids.iter().any(|r| self.grants.get(r).is_some_and(|g| g.contains(api)))
    }
}

/// A password reset code sent by mail (kept in [`crate::kv`] under `reset:<email>`).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ResetCode {
    pub code: String,
    pub user_id: i64,
    pub attempts: u8,
}

/// What a change made stale, so only those cache entries are dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stale {
    /// Everything (first-run setup, a bundle import, a removed plugin, …).
    All,
    /// The route → API index and every role's grants.
    Perms,
    /// Every cached user (a batch change whose users aren't known up front).
    Users,
    /// One user: roles, status, password, active role.
    User(i64),
    /// A role's grants, code or holders: the permission index and every user holding the role.
    Role(i64),
    /// A tenant's standing: every user of that tenant.
    Tenant(i64),
    /// API token lookups.
    ApiTokens,
    /// Revoked-token checks.
    Revoked,
}

/// Per-instance caches of what every request reads. Entries live at most a minute; a change
/// through the API clears them here at once and, through [`Kv`] events, on other instances too.
pub struct Caches {
    auth: Cache<i64, AuthEntry>,
    perms: Cache<(), Arc<PermIndex>>,
    revoked: Cache<String, bool>,
    api_tokens: Cache<String, Option<ApiTokenEntry>>,
    bus: Arc<Kv>,
}

/// An API token as the auth layer needs it, cached by the token's hash.
#[derive(Clone, Debug)]
pub struct ApiTokenEntry {
    pub id: i64,
    pub user_id: i64,
    /// Unix seconds; `None` never expires.
    pub expires_at: Option<i64>,
    /// API ids it may call; `None` for everything its user may.
    pub scopes: Option<Arc<HashSet<i64>>>,
    /// Requests per minute.
    pub rate_limit: Option<u32>,
}

impl Default for Caches {
    fn default() -> Self {
        Self::new(Arc::new(Kv::memory()))
    }
}

impl Caches {
    pub fn new(bus: Arc<Kv>) -> Self {
        let ttl = Duration::from_secs(60);
        Self {
            auth: Cache::builder().max_capacity(10_000).time_to_live(ttl).build(),
            perms: Cache::builder().max_capacity(1).time_to_live(ttl).build(),
            revoked: Cache::builder().max_capacity(100_000).time_to_live(ttl).build(),
            api_tokens: Cache::builder().max_capacity(10_000).time_to_live(ttl).build(),
            bus,
        }
    }

    /// Drops every cached user, permission and token check, on every instance.
    pub fn invalidate(&self) {
        self.invalidate_for(Stale::All);
    }

    /// Drops what `stale` names here and, through [`Kv`] events, on every other instance.
    pub fn invalidate_for(&self, stale: Stale) {
        self.invalidate_local(stale);
        self.bus.publish(Event::Invalidate(stale));
    }

    /// Drops what `stale` names on this instance only.
    pub fn invalidate_local(&self, stale: Stale) {
        match stale {
            Stale::All => {
                self.auth.invalidate_all();
                self.perms.invalidate_all();
                self.revoked.invalidate_all();
                self.api_tokens.invalidate_all();
            }
            Stale::Perms => self.perms.invalidate_all(),
            Stale::Users => self.auth.invalidate_all(),
            Stale::User(id) => self.auth.invalidate(&id),
            Stale::Role(id) => {
                self.perms.invalidate_all();
                self.drop_users_where(|e| e.all_role_ids.contains(&id));
            }
            Stale::Tenant(id) => self.drop_users_where(|e| e.tenant_id == id),
            Stale::ApiTokens => self.api_tokens.invalidate_all(),
            Stale::Revoked => self.revoked.invalidate_all(),
        }
    }

    fn drop_users_where(&self, matches: impl Fn(&AuthEntry) -> bool) {
        for (id, entry) in self.auth.iter() {
            if matches(&entry) {
                self.auth.invalidate(&*id);
            }
        }
    }

    /// Whether this user's entry is cached (for tests of what a change drops).
    #[doc(hidden)]
    pub fn has_user(&self, user_id: i64) -> bool {
        self.auth.contains_key(&user_id)
    }

    /// The API token with this hash, if one exists (expired ones included: the caller checks).
    pub async fn api_token(
        &self,
        db: &DatabaseConnection,
        hash: &str,
    ) -> Result<Option<ApiTokenEntry>, sea_orm::DbErr> {
        if let Some(hit) = self.api_tokens.get(hash) {
            return Ok(hit);
        }
        let found = api_token::Entity::find().filter(api_token::Column::TokenHash.eq(hash)).one(db).await?.map(|t| {
            ApiTokenEntry {
                id: t.id,
                user_id: t.user_id,
                expires_at: t.expires_at.map(|e| e.timestamp()),
                // An unreadable list allows nothing rather than everything.
                scopes: t.scopes.map(|s| Arc::new(serde_json::from_str(&s).unwrap_or_default())),
                rate_limit: t.rate_limit.and_then(|r| u32::try_from(r).ok()).filter(|r| *r > 0),
            }
        });
        self.api_tokens.insert(hash.to_owned(), found.clone());
        Ok(found)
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
        // Only the platform's admin role bypasses permissions.
        let is_admin = !role_ids.is_empty()
            && u.tenant_id == crate::tenant::PLATFORM
            && role::Entity::find()
                .filter(role::Column::Id.is_in(role_ids.clone()))
                .filter(role::Column::TenantId.eq(crate::tenant::PLATFORM))
                .filter(role::Column::Code.eq(ADMIN_ROLE))
                .one(db)
                .await?
                .is_some();
        let (tenant_blocked, tenant_until) = crate::tenant::standing(db, u.tenant_id).await?;
        let entry = AuthEntry {
            tenant_id: u.tenant_id,
            tenant_blocked,
            tenant_until,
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

    /// Records a revoked token here and makes other instances look it up again.
    pub fn mark_revoked(&self, jti: &str) {
        self.revoked.insert(jti.to_owned(), true);
        self.bus.publish(Event::Invalidate(Stale::Revoked));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(tenant_id: i64, roles: &[i64]) -> AuthEntry {
        AuthEntry {
            username: String::new(),
            enabled: true,
            token_version: 0,
            role_ids: roles.to_vec(),
            all_role_ids: roles.to_vec(),
            active_role_id: None,
            is_admin: false,
            tenant_id,
            tenant_blocked: None,
            tenant_until: None,
        }
    }

    /// Users 1–3: user 1 holds role 10 in tenant 0, user 2 roles 10 and 20 in tenant 0, user 3 role
    /// 30 in tenant 5. Also a cached permission index, token lookup and revocation check.
    fn warm() -> Caches {
        let c = Caches::default();
        c.auth.insert(1, entry(0, &[10]));
        c.auth.insert(2, entry(0, &[10, 20]));
        c.auth.insert(3, entry(5, &[30]));
        c.perms.insert((), Arc::default());
        c.api_tokens.insert("t".into(), None);
        c.revoked.insert("j".into(), false);
        c
    }

    fn state(c: &Caches) -> ([bool; 3], bool, bool, bool) {
        (
            [1, 2, 3].map(|u| c.has_user(u)),
            c.perms.contains_key(&()),
            c.api_tokens.contains_key("t"),
            c.revoked.contains_key("j"),
        )
    }

    #[test]
    fn invalidation_drops_only_what_changed() {
        let cases = [
            (Stale::User(2), ([true, false, true], true, true, true)),
            (Stale::Role(20), ([true, false, true], false, true, true)),
            (Stale::Role(10), ([false, false, true], false, true, true)),
            (Stale::Tenant(5), ([true, true, false], true, true, true)),
            (Stale::Perms, ([true, true, true], false, true, true)),
            (Stale::Users, ([false, false, false], true, true, true)),
            (Stale::ApiTokens, ([true, true, true], true, false, true)),
            (Stale::Revoked, ([true, true, true], true, true, false)),
            (Stale::All, ([false, false, false], false, false, false)),
        ];
        for (stale, expected) in cases {
            let c = warm();
            c.invalidate_for(stale);
            assert_eq!(state(&c), expected, "{stale:?}");
        }
    }
}
