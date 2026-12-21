//! Password hashing and JWT issuing/verification.

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use chrono::Utc;
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

/// Fewest characters (Unicode scalar values, not bytes) a password may have.
pub const MIN_PASSWORD_CHARS: usize = 8;

/// The one password rule every way of setting a password goes through: setup, reset by code, change
/// own, create/reset/import users, a new tenant's admin. Counts characters, so `密码` is two.
pub fn validate_password(password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(format!("password must be at least {MIN_PASSWORD_CHARS} characters"));
    }
    Ok(())
}

/// Hashes a password with Argon2.
///
/// Argon2 is deliberately slow (tens of milliseconds and ~19 MiB per call in release builds), so
/// it runs on the blocking pool, never on an async worker: there, a burst of logins would stall
/// every other request on that worker and push in-flight Redis calls past their response timeout
/// (500 ms in redis-rs), turning plain wrong-password attempts into 500s. A semaphore keeps at most
/// one hash per CPU going, which bounds the memory a burst can take; the rest wait asynchronously.
pub async fn hash_password(password: &str) -> anyhow::Result<String> {
    let password = password.to_owned();
    off_runtime(move || hash_password_sync(&password)).await?
}

/// Whether `password` matches the Argon2 PHC string `hash`; see [`hash_password`] for where it runs.
pub async fn verify_password(password: &str, hash: &str) -> bool {
    let (password, hash) = (password.to_owned(), hash.to_owned());
    off_runtime(move || verify_password_sync(&password, &hash)).await.unwrap_or(false)
}

/// Does the work of [`verify_password`] for a user that doesn't exist, so the time a failed login
/// takes doesn't tell which usernames do. Always `false`.
pub async fn verify_password_dummy(password: &str) -> bool {
    static DUMMY: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| hash_password_sync("no such user").expect("hash a dummy password"));
    let password = password.to_owned();
    let _ = off_runtime(move || verify_password_sync(&password, &DUMMY)).await;
    false
}

/// Runs CPU-heavy `work` on the blocking pool, at most one per CPU at a time.
async fn off_runtime<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> anyhow::Result<T> {
    static SLOTS: std::sync::LazyLock<tokio::sync::Semaphore> = std::sync::LazyLock::new(|| {
        tokio::sync::Semaphore::new(std::thread::available_parallelism().map_or(4, std::num::NonZero::get))
    });
    let _slot = SLOTS.acquire().await?;
    Ok(tokio::task::spawn_blocking(work).await?)
}

fn hash_password_sync(password: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("hash password: {e}"))
}

fn verify_password_sync(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
        .unwrap_or(false)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: i64,
    pub username: String,
    /// The user's `token_version` at issue time; bumping it ends every older session.
    pub ver: i32,
    /// Token id, listed in `sys_jwt_blacklist` on logout.
    pub jti: String,
    pub iat: i64,
    pub exp: i64,
}

pub struct Issued {
    pub token: String,
    /// Unix timestamp (seconds).
    pub expires_at: i64,
}

pub struct Jwt {
    encoding: EncodingKey,
    decoding: DecodingKey,
    expire_hours: std::sync::atomic::AtomicI64,
}

impl Jwt {
    pub fn new(secret: &str, expire_hours: i64) -> Self {
        Self {
            encoding: EncodingKey::from_secret(secret.as_bytes()),
            decoding: DecodingKey::from_secret(secret.as_bytes()),
            expire_hours: expire_hours.into(),
        }
    }

    pub fn issue(&self, user_id: i64, username: &str, version: i32) -> anyhow::Result<Issued> {
        self.issue_for(user_id, username, version, self.expire_hours() * 3600)
    }

    /// A token for so many seconds, e.g. for a background task acting as its user.
    pub fn issue_for(&self, user_id: i64, username: &str, version: i32, seconds: i64) -> anyhow::Result<Issued> {
        let now = Utc::now().timestamp();
        let exp = now + seconds;
        let claims = Claims {
            sub: user_id,
            username: username.to_string(),
            ver: version,
            jti: uuid::Uuid::new_v4().simple().to_string(),
            iat: now,
            exp,
        };
        Ok(Issued { token: encode(&Header::default(), &claims, &self.encoding)?, expires_at: exp })
    }

    pub fn expire_hours(&self) -> i64 {
        self.expire_hours.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Applies to tokens issued from now on.
    pub fn set_expire_hours(&self, hours: i64) {
        self.expire_hours.store(hours, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn verify(&self, token: &str) -> Option<Claims> {
        decode::<Claims>(token, &self.decoding, &Validation::default()).ok().map(|d| d.claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_need_eight_characters_not_bytes() {
        assert!(validate_password("1234567").is_err());
        assert!(validate_password("").is_err());
        assert!(validate_password("12345678").is_ok());
        // Seven characters but 21 bytes: still too short.
        assert!(validate_password("密码密码密码密").is_err());
        assert!(validate_password("密码密码密码密码").is_ok());
        assert_eq!(validate_password("123456").unwrap_err(), "password must be at least 8 characters");
    }

    #[tokio::test]
    async fn password_roundtrip() {
        let hash = hash_password("123456").await.unwrap();
        assert!(verify_password("123456", &hash).await);
        assert!(!verify_password("1234567", &hash).await);
        assert!(!verify_password_dummy("123456").await);
    }

    /// Hashing must not hold an async worker: with one worker, a ticker keeps ticking while a
    /// burst of password checks runs (a blocked worker would stall it for a whole hash or more).
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn password_checks_leave_the_runtime_free() {
        let hash = hash_password("123456").await.unwrap();
        let start = std::time::Instant::now();
        let checks: Vec<_> = (0..8)
            .map(|_| {
                let hash = hash.clone();
                tokio::spawn(async move { verify_password("wrong", &hash).await })
            })
            .collect();
        let mut worst = std::time::Duration::ZERO;
        let mut last = std::time::Instant::now();
        while !checks.iter().all(tokio::task::JoinHandle::is_finished) {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            worst = worst.max(last.elapsed());
            last = std::time::Instant::now();
        }
        let took = start.elapsed();
        for c in checks {
            assert!(!c.await.unwrap());
        }
        // Eight checks take many ticks; a stalled runtime shows up as a gap as long as one hash.
        assert!(worst < took / 4, "the runtime stalled for {worst:?} of {took:?}");
    }

    #[test]
    fn jwt_roundtrip() {
        let jwt = Jwt::new("secret", 1);
        let token = jwt.issue(7, "alice", 3).unwrap().token;
        let claims = jwt.verify(&token).unwrap();
        assert_eq!((claims.sub, claims.username.as_str(), claims.ver), (7, "alice", 3));
        assert_eq!(claims.jti.len(), 32);
        assert!(Jwt::new("other", 1).verify(&token).is_none());
    }
}
