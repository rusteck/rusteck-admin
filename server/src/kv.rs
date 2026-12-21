//! Short-lived shared state (captchas, login failures, reset codes) and events between instances.
//!
//! In memory by default, which is right for a single instance. With `REDIS_URL` set, the values
//! live in Redis and events (caches to drop, settings to reload) reach every instance, so several
//! instances can run behind one load balancer.
//!
//! Anyone can make captchas (`GET /api/auth/captcha` is public), so in memory they get a store of
//! their own ([`is_bulk`]): however many are made, they can only push out other captchas, never the
//! login failures, lockouts and reset codes that hold attackers back. Making captchas is also
//! limited per address (see `api::auth`). Redis has one key space, so there the per-address limit
//! and a `maxmemory-policy` of `noeviction` or `volatile-ttl` (captchas expire first) protect it.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use futures::StreamExt;
use moka::sync::Cache;
use redis::AsyncCommands;
use serde::{Serialize, de::DeserializeOwned};

use crate::security::Stale;

const PREFIX: &str = "rusteck:";
const CHANNEL: &str = "rusteck:events";
/// Values never live longer than this, whatever TTL is asked for (bounds the memory store).
const MAX_TTL: Duration = Duration::from_secs(24 * 3600);

/// Something other instances must react to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Users, roles or permissions changed: drop the cached ones named.
    Invalidate(Stale),
    /// System settings changed: read them again.
    Settings,
    /// This user's notifications changed (`None`: possibly anyone's).
    Notify(Option<i64>),
}

impl Event {
    fn name(self) -> String {
        match self {
            Self::Invalidate(stale) => match stale {
                Stale::All => "invalidate".into(),
                Stale::Perms => "invalidate:perms".into(),
                Stale::Users => "invalidate:users".into(),
                Stale::User(id) => format!("invalidate:user:{id}"),
                Stale::Role(id) => format!("invalidate:role:{id}"),
                Stale::Tenant(id) => format!("invalidate:tenant:{id}"),
                Stale::ApiTokens => "invalidate:tokens".into(),
                Stale::Revoked => "invalidate:revoked".into(),
            },
            Self::Settings => "settings".into(),
            Self::Notify(None) => "notify".into(),
            Self::Notify(Some(user)) => format!("notify:{user}"),
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "invalidate" => Some(Self::Invalidate(Stale::All)),
            "invalidate:perms" => Some(Self::Invalidate(Stale::Perms)),
            "invalidate:users" => Some(Self::Invalidate(Stale::Users)),
            "invalidate:tokens" => Some(Self::Invalidate(Stale::ApiTokens)),
            "invalidate:revoked" => Some(Self::Invalidate(Stale::Revoked)),
            "settings" => Some(Self::Settings),
            "notify" => Some(Self::Notify(None)),
            _ => {
                if let Some(rest) = s.strip_prefix("invalidate:") {
                    let (kind, id) = rest.split_once(':')?;
                    let id = id.parse().ok()?;
                    return match kind {
                        "user" => Some(Self::Invalidate(Stale::User(id))),
                        "role" => Some(Self::Invalidate(Stale::Role(id))),
                        "tenant" => Some(Self::Invalidate(Stale::Tenant(id))),
                        _ => None,
                    };
                }
                s.strip_prefix("notify:")?.parse().ok().map(|user| Self::Notify(Some(user)))
            }
        }
    }
}

/// Keys anyone can create without signing in, kept apart from the security state in memory.
const BULK_PREFIXES: &[&str] = &["captcha:"];
/// Entries the security store holds: login failures (per username and per address), lockouts,
/// reset codes, rate limits. Only reached by attempts that are themselves limited per address.
const SECURE_CAPACITY: u64 = 200_000;
/// Captchas in memory at once; past this the least useful ones go (only captchas).
const BULK_CAPACITY: u64 = 100_000;

/// Whether `key` lives in the evictable store for public, high-volume keys (captchas).
pub fn is_bulk(key: &str) -> bool {
    BULK_PREFIXES.iter().any(|p| key.starts_with(p))
}

type Store = Cache<String, (String, Instant)>;

enum Backend {
    Memory { secure: Store, bulk: Store },
    Redis { client: redis::Client, conn: redis::aio::ConnectionManager },
}

/// The store one key lives in.
enum View<'a> {
    Memory(&'a Store),
    Redis(&'a redis::aio::ConnectionManager),
}

pub struct Kv {
    backend: Backend,
    /// Tells this instance's own events apart from other instances'.
    instance: String,
}

impl std::fmt::Debug for Kv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.is_shared() { "Kv(redis)" } else { "Kv(memory)" })
    }
}

impl Default for Kv {
    fn default() -> Self {
        Self::memory()
    }
}

pub type KvResult<T> = Result<T, anyhow::Error>;

impl Kv {
    pub fn memory() -> Self {
        Self::memory_sized(SECURE_CAPACITY, BULK_CAPACITY)
    }

    fn memory_sized(secure: u64, bulk: u64) -> Self {
        let secure = Cache::builder().max_capacity(secure).time_to_live(MAX_TTL).build();
        // Least recently used goes: a flood can't keep a fresh captcha out (the default TinyLFU
        // would turn new keys away once the store is full of equally rare ones).
        let bulk = Cache::builder()
            .max_capacity(bulk)
            .time_to_live(MAX_TTL)
            .eviction_policy(moka::policy::EvictionPolicy::lru())
            .build();
        Self { backend: Backend::Memory { secure, bulk }, instance: uuid::Uuid::new_v4().simple().to_string() }
    }

    /// Connects to Redis, e.g. `redis://:password@host:6379/0`.
    pub async fn redis(url: &str) -> KvResult<Self> {
        let client = redis::Client::open(url)?;
        let conn = client.get_connection_manager().await?;
        Ok(Self { backend: Backend::Redis { client, conn }, instance: uuid::Uuid::new_v4().simple().to_string() })
    }

    /// Where `key` lives.
    fn view(&self, key: &str) -> View<'_> {
        match &self.backend {
            Backend::Memory { bulk, .. } if is_bulk(key) => View::Memory(bulk),
            Backend::Memory { secure, .. } => View::Memory(secure),
            Backend::Redis { conn, .. } => View::Redis(conn),
        }
    }

    /// Whether other instances see these values (Redis).
    pub fn is_shared(&self) -> bool {
        matches!(self.backend, Backend::Redis { .. })
    }

    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> KvResult<Option<T>> {
        let raw = match self.view(key) {
            View::Memory(c) => c.get(key).filter(|(_, until)| *until > Instant::now()).map(|(v, _)| v),
            View::Redis(conn) => conn.clone().get::<_, Option<String>>(format!("{PREFIX}{key}")).await?,
        };
        Ok(raw.and_then(|v| serde_json::from_str(&v).ok()))
    }

    pub async fn set<T: Serialize>(&self, key: &str, value: &T, ttl: Duration) -> KvResult<()> {
        let raw = serde_json::to_string(value)?;
        let ttl = ttl.min(MAX_TTL);
        match self.view(key) {
            View::Memory(c) => c.insert(key.to_owned(), (raw, Instant::now() + ttl)),
            View::Redis(conn) => {
                let ms = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX).max(1);
                conn.clone().pset_ex::<_, _, ()>(format!("{PREFIX}{key}"), raw, ms).await?;
            }
        }
        Ok(())
    }

    /// Reads and removes a value in one step, so it can be used once only.
    pub async fn take<T: DeserializeOwned>(&self, key: &str) -> KvResult<Option<T>> {
        let raw = match self.view(key) {
            View::Memory(c) => c.remove(key).filter(|(_, until)| *until > Instant::now()).map(|(v, _)| v),
            View::Redis(conn) => {
                redis::cmd("GETDEL")
                    .arg(format!("{PREFIX}{key}"))
                    .query_async::<Option<String>>(&mut conn.clone())
                    .await?
            }
        };
        Ok(raw.and_then(|v| serde_json::from_str(&v).ok()))
    }

    pub async fn delete(&self, key: &str) -> KvResult<()> {
        match self.view(key) {
            View::Memory(c) => c.invalidate(key),
            View::Redis(conn) => conn.clone().del::<_, ()>(format!("{PREFIX}{key}")).await?,
        }
        Ok(())
    }

    /// Adds one to a counter that starts when first counted and lasts `ttl`; returns the new count.
    pub async fn incr(&self, key: &str, ttl: Duration) -> KvResult<u64> {
        let ttl = ttl.min(MAX_TTL);
        match self.view(key) {
            View::Memory(c) => {
                let now = Instant::now();
                let entry = c.entry(key.to_owned()).and_upsert_with(|old| match old {
                    Some(e) if e.value().1 > now => {
                        let (count, until) = e.into_value();
                        ((count.parse::<u64>().unwrap_or(0) + 1).to_string(), until)
                    }
                    _ => ("1".to_owned(), now + ttl),
                });
                Ok(entry.into_value().0.parse().unwrap_or(1))
            }
            View::Redis(conn) => {
                let ms = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX).max(1);
                let (count,): (u64,) = redis::pipe()
                    .atomic()
                    .cmd("INCR")
                    .arg(format!("{PREFIX}{key}"))
                    .cmd("PEXPIRE")
                    .arg(format!("{PREFIX}{key}"))
                    .arg(ms)
                    .arg("NX")
                    .ignore()
                    .query_async(&mut conn.clone())
                    .await?;
                Ok(count)
            }
        }
    }

    /// Takes one back from a live counter of [`Kv::incr`] (never below zero, keeping its expiry);
    /// a missing or expired counter stays missing.
    pub async fn decr(&self, key: &str) -> KvResult<()> {
        match self.view(key) {
            View::Memory(c) => {
                let now = Instant::now();
                c.entry(key.to_owned()).and_upsert_with(|old| match old {
                    Some(e) if e.value().1 > now => {
                        let (count, until) = e.into_value();
                        (count.parse::<u64>().unwrap_or(0).saturating_sub(1).to_string(), until)
                    }
                    // Born expired: reads and `incr` treat it as absent.
                    _ => ("0".to_owned(), now),
                });
            }
            View::Redis(conn) => {
                redis::cmd("EVAL")
                    .arg(
                        "if redis.call('EXISTS', KEYS[1]) == 0 then return 0 end \
                         local n = redis.call('DECR', KEYS[1]) \
                         if n < 0 then redis.call('SET', KEYS[1], 0, 'KEEPTTL') return 0 end \
                         return n",
                    )
                    .arg(1)
                    .arg(format!("{PREFIX}{key}"))
                    .query_async::<i64>(&mut conn.clone())
                    .await?;
            }
        }
        Ok(())
    }

    /// Sets the key only if it is absent; `true` when this call set it (a lock or a rate limit).
    pub async fn claim(&self, key: &str, ttl: Duration) -> KvResult<bool> {
        let ttl = ttl.min(MAX_TTL);
        match self.view(key) {
            View::Memory(c) => {
                let now = Instant::now();
                let entry =
                    c.entry(key.to_owned()).or_insert_with_if(|| ("1".into(), now + ttl), |(_, until)| *until <= now);
                Ok(entry.is_fresh() || entry.is_old_value_replaced())
            }
            View::Redis(conn) => {
                let ms = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX).max(1);
                let set: Option<String> = redis::cmd("SET")
                    .arg(format!("{PREFIX}{key}"))
                    .arg("1")
                    .arg("NX")
                    .arg("PX")
                    .arg(ms)
                    .query_async(&mut conn.clone())
                    .await?;
                Ok(set.is_some())
            }
        }
    }

    /// Tells the other instances (this one handles its own change directly).
    pub fn publish(&self, event: Event) {
        let Backend::Redis { conn, .. } = &self.backend else { return };
        let mut conn = conn.clone();
        let message = format!("{}:{}", self.instance, event.name());
        tokio::spawn(async move {
            if let Err(e) = conn.publish::<_, _, ()>(CHANNEL, message).await {
                tracing::warn!(error = %e, "could not publish an event to other instances");
            }
        });
    }

    /// Calls `handle` for every event another instance publishes; reconnects when Redis drops.
    pub fn listen(self: &Arc<Self>, handle: impl Fn(Event) + Send + Sync + 'static) {
        let Backend::Redis { client, .. } = &self.backend else { return };
        let client = client.clone();
        let own = format!("{}:", self.instance);
        tokio::spawn(async move {
            loop {
                match client.get_async_pubsub().await {
                    Ok(mut pubsub) => match pubsub.subscribe(CHANNEL).await {
                        Ok(()) => {
                            let mut messages = pubsub.on_message();
                            while let Some(msg) = messages.next().await {
                                let Ok(text) = msg.get_payload::<String>() else { continue };
                                if text.starts_with(&own) {
                                    continue;
                                }
                                if let Some(event) = text.split_once(':').and_then(|(_, name)| Event::parse(name)) {
                                    handle(event);
                                }
                            }
                            tracing::warn!("lost the Redis event subscription; reconnecting");
                        }
                        Err(e) => tracing::warn!(error = %e, "could not subscribe to Redis events"),
                    },
                    Err(e) => tracing::warn!(error = %e, "could not connect to Redis for events"),
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_survive_the_wire() {
        let stale = [
            Stale::All,
            Stale::Perms,
            Stale::Users,
            Stale::User(3),
            Stale::Role(4),
            Stale::Tenant(5),
            Stale::ApiTokens,
            Stale::Revoked,
        ];
        for e in stale.map(Event::Invalidate).into_iter().chain([
            Event::Settings,
            Event::Notify(None),
            Event::Notify(Some(7)),
        ]) {
            assert_eq!(Event::parse(&e.name()), Some(e));
        }
        assert_eq!(Event::parse("invalidate:role:x"), None);
        assert_eq!(Event::parse("invalidate:menu:1"), None);
        assert_eq!(Event::parse("notify:x"), None);
    }

    #[tokio::test]
    async fn memory_values_expire_and_take_once() {
        let kv = Kv::memory();
        kv.set("a", &5u32, Duration::from_millis(50)).await.unwrap();
        assert_eq!(kv.get::<u32>("a").await.unwrap(), Some(5));
        assert_eq!(kv.take::<u32>("a").await.unwrap(), Some(5));
        assert_eq!(kv.take::<u32>("a").await.unwrap(), None);
        kv.set("b", &1u8, Duration::from_millis(30)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(kv.get::<u8>("b").await.unwrap(), None);
    }

    /// Flooding captchas pushes out only captchas: login failures and reset codes stay.
    #[tokio::test]
    async fn captchas_cannot_evict_security_state() {
        let kv = Kv::memory_sized(1_000, 50);
        assert!(is_bulk("captcha:abc") && !is_bulk("login-fails:demo") && !is_bulk("captcha-rate:1.2.3.4"));
        kv.incr("login-fails:demo", Duration::from_secs(60)).await.unwrap();
        kv.set("reset:a@example.com", &"123456", Duration::from_secs(60)).await.unwrap();
        for i in 0..5_000 {
            kv.set(&format!("captcha:{i}"), &"ABCD", Duration::from_secs(60)).await.unwrap();
        }
        let Backend::Memory { secure, bulk } = &kv.backend else { unreachable!() };
        secure.run_pending_tasks();
        bulk.run_pending_tasks();
        assert!(bulk.entry_count() <= 50, "captchas stay within their store: {}", bulk.entry_count());
        assert_eq!(secure.entry_count(), 2);
        assert_eq!(kv.incr("login-fails:demo", Duration::from_secs(60)).await.unwrap(), 2);
        assert_eq!(kv.get::<String>("reset:a@example.com").await.unwrap().as_deref(), Some("123456"));
        assert_eq!(kv.get::<String>("captcha:4999").await.unwrap().as_deref(), Some("ABCD"), "recent ones work");
    }

    #[tokio::test]
    async fn memory_claims_until_expiry() {
        let kv = Kv::memory();
        assert!(kv.claim("lock", Duration::from_millis(40)).await.unwrap());
        assert!(!kv.claim("lock", Duration::from_millis(40)).await.unwrap());
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(kv.claim("lock", Duration::from_millis(40)).await.unwrap());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn memory_counts_concurrent_increments() {
        let kv = Arc::new(Kv::memory());
        let tasks: Vec<_> = (0..64)
            .map(|_| {
                let kv = kv.clone();
                tokio::spawn(async move { kv.incr("n", Duration::from_secs(5)).await.unwrap() })
            })
            .collect();
        let mut seen: Vec<u64> = futures::future::join_all(tasks).await.into_iter().map(Result::unwrap).collect();
        seen.sort_unstable();
        assert_eq!(seen, (1..=64).collect::<Vec<_>>(), "every increment gets its own count");
        kv.decr("n").await.unwrap();
        assert_eq!(kv.incr("n", Duration::from_secs(5)).await.unwrap(), 64);
    }

    #[tokio::test]
    async fn memory_decr_floors_and_keeps_absent_counters_absent() {
        let kv = Kv::memory();
        kv.decr("none").await.unwrap();
        assert_eq!(kv.incr("none", Duration::from_secs(5)).await.unwrap(), 1, "decr did not create it");
        kv.decr("none").await.unwrap();
        kv.decr("none").await.unwrap();
        assert_eq!(kv.incr("none", Duration::from_secs(5)).await.unwrap(), 1, "never below zero");
        kv.incr("short", Duration::from_millis(30)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        kv.decr("short").await.unwrap();
        assert_eq!(kv.incr("short", Duration::from_secs(5)).await.unwrap(), 1);
    }

    /// Runs against a real server when `TEST_REDIS_URL` is set.
    #[tokio::test]
    async fn redis_values_and_events() {
        let Ok(url) = std::env::var("TEST_REDIS_URL") else { return };
        let a = Arc::new(Kv::redis(&url).await.unwrap());
        let b = Arc::new(Kv::redis(&url).await.unwrap());
        let key = format!("test:{}", uuid::Uuid::new_v4().simple());
        a.set(&key, &"x", Duration::from_secs(5)).await.unwrap();
        assert_eq!(b.take::<String>(&key).await.unwrap().as_deref(), Some("x"));
        assert_eq!(a.get::<String>(&key).await.unwrap(), None);
        assert!(a.claim(&key, Duration::from_secs(5)).await.unwrap());
        assert!(!b.claim(&key, Duration::from_secs(5)).await.unwrap());
        a.delete(&key).await.unwrap();
        let count = format!("{key}:n");
        b.decr(&count).await.unwrap();
        assert_eq!(a.incr(&count, Duration::from_secs(5)).await.unwrap(), 1, "decr did not create it");
        assert_eq!(b.incr(&count, Duration::from_secs(5)).await.unwrap(), 2);
        for _ in 0..3 {
            a.decr(&count).await.unwrap();
        }
        assert_eq!(b.incr(&count, Duration::from_secs(5)).await.unwrap(), 1, "never below zero");
        a.delete(&count).await.unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        b.listen(move |e| {
            let _ = tx.send(e);
        });
        let own = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = own.clone();
        a.listen(move |e| seen.lock().unwrap().push(e));
        tokio::time::sleep(Duration::from_millis(300)).await;
        a.publish(Event::Settings);
        let got = tokio::time::timeout(Duration::from_secs(3), rx.recv()).await.unwrap();
        assert_eq!(got, Some(Event::Settings));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(own.lock().unwrap().is_empty(), "an instance ignores its own events");
    }
}
