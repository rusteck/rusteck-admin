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
}

const DEV_SECRET: &str = "rusteck-dev-secret-change-me";

impl Config {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        let jwt_secret = env::var("JWT_SECRET").unwrap_or_else(|_| {
            tracing::warn!("JWT_SECRET is not set; using an insecure development secret");
            DEV_SECRET.to_string()
        });
        Self {
            database_url: env::var("DATABASE_URL")
                .unwrap_or_else(|_| "postgres://rusteck:rusteck@localhost:5432/rusteck".to_string()),
            server_addr: env::var("SERVER_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string()),
            jwt_secret,
            jwt_expire_hours: env::var("JWT_EXPIRE_HOURS").ok().and_then(|v| v.parse().ok()).unwrap_or(24),
            static_dir: env::var("STATIC_DIR").ok().filter(|v| !v.is_empty()),
        }
    }
}
