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

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: i64,
    pub username: String,
    pub iat: i64,
    pub exp: i64,
}

pub struct Jwt {
    encoding: EncodingKey,
    decoding: DecodingKey,
    expire_hours: i64,
}

impl Jwt {
    pub fn new(secret: &str, expire_hours: i64) -> Self {
        Self {
            encoding: EncodingKey::from_secret(secret.as_bytes()),
            decoding: DecodingKey::from_secret(secret.as_bytes()),
            expire_hours,
        }
    }

    /// Returns the token and its expiry as a unix timestamp.
    pub fn issue(&self, user_id: i64, username: &str) -> anyhow::Result<(String, i64)> {
        let now = Utc::now().timestamp();
        let exp = now + self.expire_hours * 3600;
        let claims = Claims { sub: user_id, username: username.to_string(), iat: now, exp };
        Ok((encode(&Header::default(), &claims, &self.encoding)?, exp))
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
        let (token, _) = jwt.issue(7, "alice").unwrap();
        let claims = jwt.verify(&token).unwrap();
        assert_eq!((claims.sub, claims.username.as_str()), (7, "alice"));
        assert!(Jwt::new("other", 1).verify(&token).is_none());
    }
}
