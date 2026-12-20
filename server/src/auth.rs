//! Password hashing and JWT issuing/verification.

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use chrono::Utc;
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

pub fn hash_password(password: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("hash password: {e}"))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
        .unwrap_or(false)
}

/// Does the work of [`verify_password`] for a user that doesn't exist, so the time a failed login
/// takes doesn't tell which usernames do. Always `false`.
pub fn verify_password_dummy(password: &str) -> bool {
    static DUMMY: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| hash_password("no such user").expect("hash a dummy password"));
    let _ = verify_password(password, &DUMMY);
    false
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
    fn password_roundtrip() {
        let hash = hash_password("123456").unwrap();
        assert!(verify_password("123456", &hash));
        assert!(!verify_password("1234567", &hash));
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
