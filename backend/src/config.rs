use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum DbConfig {
    Url(String),
    Parts {
        host: String,
        port: u16,
        user: String,
        password: String,
        database: String,
    },
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub db: DbConfig,
    pub bind_addr: String,
    pub db_max_connections: u32,
    pub session_ttl_hours: i64,
    pub cookie_secure: bool,
    pub allowed_origins: Vec<String>,
    pub upload_dir: PathBuf,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        let db = match env::var("DATABASE_URL") {
            Ok(url) if !url.trim().is_empty() => DbConfig::Url(url),
            _ => {
                let host = env::var("PGHOST")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "127.0.0.1".to_string());
                let port = env::var("PGPORT")
                    .ok()
                    .and_then(|v| v.parse::<u16>().ok())
                    .unwrap_or(5432);
                let user = env::var("PGUSER")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        "DATABASE_URL o PGUSER/PGPASSWORD son obligatorios".to_string()
                    })?;
                let password = env::var("PGPASSWORD")
                    .map_err(|_| "DATABASE_URL o PGPASSWORD son obligatorios".to_string())?;
                let database = env::var("PGDATABASE")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "territorio".to_string());
                DbConfig::Parts {
                    host,
                    port,
                    user,
                    password,
                    database,
                }
            }
        };

        let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".to_string());
        let db_max_connections = env::var("DB_MAX_CONNECTIONS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(8)
            .clamp(1, 20);
        let session_ttl_hours = env::var("SESSION_TTL_HOURS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(12)
            .clamp(1, 168);
        let cookie_secure = env::var("COOKIE_SECURE")
            .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(true);
        let allowed_origins = env::var("ALLOWED_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let upload_dir =
            PathBuf::from(env::var("UPLOAD_DIR").unwrap_or_else(|_| "/data/uploads".to_string()));

        Ok(Self {
            db,
            bind_addr,
            db_max_connections,
            session_ttl_hours,
            cookie_secure,
            allowed_origins,
            upload_dir,
        })
    }
}
