use std::env;

/// Runtime configuration, read from the environment (and `.env` when present).
#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub server_addr: String,
    pub jwt_secret: String,
    pub jwt_expire_hours: i64,
    /// Built front end (`web/dist`) to serve from `/`; unset in development.
    pub static_dir: Option<String>,
    pub settings: crate::Settings,
}

/// A random secret for this process only: tokens stop working on restart.
/// Never fall back to a fixed value, which would be public in the repository.
fn random_secret() -> String {
    use argon2::password_hash::rand_core::{OsRng, RngCore};
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse<T: std::str::FromStr>(key: &str) -> Option<T> {
    env::var(key).ok().and_then(|v| v.trim().parse().ok())
}

fn security_from_env() -> crate::security::Security {
    let defaults = crate::security::Security::default();
    crate::security::Security {
        // CAPTCHA_AFTER_FAILURES: 0 = always, -1 = never.
        captcha_after_failures: match parse::<i64>("CAPTCHA_AFTER_FAILURES") {
            Some(n) if n < 0 => None,
            Some(n) => Some(n as u32),
            None => defaults.captcha_after_failures,
        },
        max_login_failures: parse("MAX_LOGIN_FAILURES").unwrap_or(defaults.max_login_failures),
        lockout: parse("LOGIN_LOCKOUT_MINUTES")
            .map_or(defaults.lockout, |m: u64| std::time::Duration::from_secs(m * 60)),
        single_login: parse("SINGLE_LOGIN").unwrap_or(defaults.single_login),
    }
}

impl Config {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        let jwt_secret = env::var("JWT_SECRET").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| {
            tracing::warn!("JWT_SECRET is not set; using a random secret, so sessions end when the server restarts");
            random_secret()
        });
        Self {
            database_url: env::var("DATABASE_URL")
                .unwrap_or_else(|_| "postgres://rusteck:rusteck@localhost:5432/rusteck".to_string()),
            server_addr: env::var("SERVER_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string()),
            jwt_secret,
            jwt_expire_hours: env::var("JWT_EXPIRE_HOURS").ok().and_then(|v| v.parse().ok()).unwrap_or(24),
            static_dir: env::var("STATIC_DIR").ok().filter(|v| !v.is_empty()),
            settings: crate::Settings {
                security: security_from_env(),
                storage: crate::storage::Storage {
                    dir: env::var("UPLOAD_DIR")
                        .ok()
                        .filter(|v| !v.is_empty())
                        .unwrap_or_else(|| "uploads".into())
                        .into(),
                    max_bytes: parse::<usize>("UPLOAD_MAX_MB").unwrap_or(10) * 1024 * 1024,
                },
                // SCHEDULER=false keeps this instance from running jobs.
                scheduler: parse("SCHEDULER").unwrap_or(true),
                plugins: crate::plugins::installed(),
                codegen_root: std::env::var("CODEGEN_ROOT").ok().filter(|s| !s.is_empty()).map(Into::into),
            },
        }
    }
}
