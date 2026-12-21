use std::env;

/// Runtime configuration, read from the environment (and `.env` when present).
#[derive(Clone, Debug)]
pub struct Config {
    /// `None`: no database yet; the server starts in [`crate::dbsetup`] mode to choose one.
    pub database_url: Option<String>,
    /// Where a database chosen in the browser is saved (`DATABASE_FILE`).
    pub database_file: std::path::PathBuf,
    /// More databases, `DATABASE_URL_<ALIAS>`: `(alias, url)`, alias in lower case.
    pub extra_databases: Vec<(String, String)>,
    pub server_addr: String,
    pub jwt_secret: String,
    pub jwt_expire_hours: i64,
    /// A built front end (`web/dist`) to serve from `/` instead of the one in the binary.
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

/// Placeholders that have appeared in docs, `.env.example`, or the demo Compose file.
const INSECURE_JWT_SECRETS: &[&str] = &[
    "change-me",
    "demo-only-change-me-in-real-deploys",
    "secret",
    "jwt-secret",
    "jwt_secret",
    "your-secret",
    "your-secret-here",
    "changeme",
];

/// Reject empty, short, or known-public secrets so a copied `.env.example` cannot ship.
pub fn validate_jwt_secret(secret: &str) -> Result<(), String> {
    let s = secret.trim();
    if s.len() < 16 {
        return Err("JWT_SECRET must be at least 16 characters (use: openssl rand -hex 32)".into());
    }
    if INSECURE_JWT_SECRETS.iter().any(|b| s.eq_ignore_ascii_case(b)) {
        return Err(format!(
            "JWT_SECRET {s:?} is a known insecure placeholder; set a long random value (openssl rand -hex 32)"
        ));
    }
    Ok(())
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
        max_ip_login_failures: parse("MAX_IP_LOGIN_FAILURES").unwrap_or(defaults.max_ip_login_failures),
        lockout: parse("LOGIN_LOCKOUT_MINUTES")
            .map_or(defaults.lockout, |m: u64| std::time::Duration::from_secs(m * 60)),
        single_login: parse("SINGLE_LOGIN").unwrap_or(defaults.single_login),
    }
}

impl Config {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        let jwt_secret = match env::var("JWT_SECRET").ok().filter(|s| !s.trim().is_empty()) {
            Some(secret) => match validate_jwt_secret(&secret) {
                Ok(()) => secret,
                Err(msg) => {
                    eprintln!("{msg}");
                    std::process::exit(2);
                }
            },
            None => {
                tracing::warn!(
                    "JWT_SECRET is not set; using a random secret, so sessions end when the server restarts"
                );
                random_secret()
            }
        };
        let database_file: std::path::PathBuf =
            var("DATABASE_FILE").unwrap_or_else(|| "data/database.url".into()).into();
        Self {
            database_url: var("DATABASE_URL").or_else(|| {
                std::fs::read_to_string(&database_file).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
            }),
            database_file,
            extra_databases: extra_databases(),
            server_addr: env::var("SERVER_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string()),
            jwt_secret,
            jwt_expire_hours: env::var("JWT_EXPIRE_HOURS").ok().and_then(|v| v.parse().ok()).unwrap_or(24),
            static_dir: env::var("STATIC_DIR").ok().filter(|v| !v.is_empty()),
            settings: crate::Settings {
                security: security_from_env(),
                storage: storage_from_env().unwrap_or_else(|e| {
                    eprintln!("storage config: {e}");
                    std::process::exit(2)
                }),
                // SCHEDULER=false keeps this instance from running jobs.
                scheduler: parse("SCHEDULER").unwrap_or(true),
                queue_workers: parse("QUEUE_WORKERS").unwrap_or(4),
                plugins: crate::plugins::installed(),
                codegen_root: std::env::var("CODEGEN_ROOT").ok().filter(|s| !s.is_empty()).map(Into::into),
                demo: var("DEMO_MODE").is_some_and(|v| v == "true" || v == "1"),
                demo_accounts: var("DEMO_ACCOUNTS")
                    .map(|v| crate::state::DemoAccount::parse_list(&v))
                    .unwrap_or_default(),
                redis_url: var("REDIS_URL"),
                trusted_proxies: crate::client::TrustedProxies::parse(&var("TRUSTED_PROXIES").unwrap_or_default())
                    .unwrap_or_else(|e| {
                        eprintln!("{e}");
                        std::process::exit(2)
                    }),
                ai: crate::ai::Ai::from_env()
                    .unwrap_or_else(|e| {
                        eprintln!("AI config: {e}");
                        std::process::exit(2)
                    })
                    .map(std::sync::Arc::new),
                // Connected in `main`.
                databases: Default::default(),
                mailer: mailer_from_env().unwrap_or_else(|e| {
                    eprintln!("mail config: {e}");
                    std::process::exit(2)
                }),
                // Unset: a fresh one per start, printed in the log while setup is pending.
                setup_token: Some(
                    // Trimmed like the token typed into the wizard, so a pasted trailing newline still matches.
                    env::var("SETUP_TOKEN")
                        .ok()
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| random_secret()[..32].to_owned()),
                ),
                complete_setup: false,
            },
        }
    }
}

/// Variable names that look like extra databases but are something else.
const NOT_DATABASES: &[&str] = &["DATABASE_URL_FILE"];

/// `DATABASE_URL_REPORTS=postgres://…` → `("reports", "postgres://…")`, sorted by alias.
fn extra_databases() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = env::vars()
        .filter(|(k, v)| !v.trim().is_empty() && !NOT_DATABASES.contains(&k.as_str()))
        .filter_map(|(k, v)| {
            let alias = k.strip_prefix("DATABASE_URL_")?.to_ascii_lowercase();
            if crate::codegen::is_ident(&alias) {
                Some((alias, v.trim().to_owned()))
            } else {
                eprintln!("ignoring {k}: the part after DATABASE_URL_ must be letters, digits and _");
                None
            }
        })
        .collect();
    out.sort();
    out
}

fn var(key: &str) -> Option<String> {
    env::var(key).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// `STORAGE=s3` keeps uploads in a bucket (`S3_*`); anything else, in `UPLOAD_DIR`.
fn storage_from_env() -> anyhow::Result<crate::storage::Storage> {
    let dir: std::path::PathBuf = var("UPLOAD_DIR").unwrap_or_else(|| "uploads".into()).into();
    let max = var("UPLOAD_MAX_MB").and_then(|v| v.parse::<usize>().ok()).unwrap_or(10) * 1024 * 1024;
    match var("STORAGE").as_deref() {
        None | Some("local") => Ok(crate::storage::Storage::new(dir, max)),
        Some("s3") => {
            let need = |k: &str| var(k).ok_or_else(|| anyhow::anyhow!("STORAGE=s3 needs {k}"));
            let config = crate::storage::S3Config {
                bucket: need("S3_BUCKET")?,
                region: var("S3_REGION").unwrap_or_else(|| "us-east-1".into()),
                endpoint: var("S3_ENDPOINT"),
                access_key_id: need("S3_ACCESS_KEY_ID")?,
                secret_access_key: need("S3_SECRET_ACCESS_KEY")?,
                virtual_hosted: var("S3_VIRTUAL_HOSTED").is_some_and(|v| v == "true" || v == "1"),
                public_url: var("S3_PUBLIC_URL"),
            };
            crate::storage::Storage::s3(dir, &config, max)
        }
        Some(other) => anyhow::bail!("STORAGE must be local or s3, not {other}"),
    }
}

/// Mail is on when `SMTP_HOST` is set.
fn mailer_from_env() -> anyhow::Result<Option<std::sync::Arc<crate::mail::Mailer>>> {
    let Some(host) = var("SMTP_HOST") else { return Ok(None) };
    let security = var("SMTP_SECURITY").unwrap_or_else(|| "starttls".into());
    let default_port = match security.as_str() {
        "tls" => 465,
        "none" => 25,
        _ => 587,
    };
    let config = crate::mail::SmtpConfig {
        port: var("SMTP_PORT").and_then(|p| p.parse().ok()).unwrap_or(default_port),
        username: var("SMTP_USER"),
        password: var("SMTP_PASSWORD"),
        from: var("SMTP_FROM").ok_or_else(|| anyhow::anyhow!("SMTP_HOST needs SMTP_FROM"))?,
        host,
        security,
    };
    Ok(Some(std::sync::Arc::new(crate::mail::Mailer::smtp(&config)?)))
}

#[cfg(test)]
mod tests {
    use super::validate_jwt_secret;

    #[test]
    fn rejects_known_and_short_secrets() {
        for bad in ["change-me", "demo-only-change-me-in-real-deploys", "secret", "short", ""] {
            assert!(validate_jwt_secret(bad).is_err(), "{bad:?}");
        }
        assert!(validate_jwt_secret("openssl-rand-hex-32-ok!!").is_ok());
    }
}
