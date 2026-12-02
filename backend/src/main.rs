mod config;
mod db;
mod error;
mod modules;

use axum::Router;
use axum::middleware;
use axum::routing::{delete, get, post};
use sqlx::PgPool;
use std::net::SocketAddr;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::config::AppConfig;
use crate::modules::auth::{self, LoginRateLimiter};
use crate::modules::{health, projects, users};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: AppConfig,
    pub rate_limiter: LoginRateLimiter,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("territorio_api=info,tower_http=info")),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(String::as_str).unwrap_or("serve");

    let config = match AppConfig::from_env() {
        Ok(cfg) => cfg,
        Err(msg) => {
            tracing::error!("Error de configuración: {msg}");
            std::process::exit(1);
        }
    };

    let pool = match db::connect_pool(&config).await {
        Ok(p) => p,
        Err(err) => {
            tracing::error!("No se pudo conectar a PostgreSQL: {err}");
            std::process::exit(1);
        }
    };

    if let Err(err) = db::run_migrations(&pool).await {
        tracing::error!("Error aplicando migraciones: {err}");
        std::process::exit(1);
    }

    match command {
        "bootstrap-admin" => {
            if let Err(msg) = auth::bootstrap_admin(&pool).await {
                tracing::error!("Bootstrap fallido: {msg}");
                std::process::exit(1);
            }
        }
        "serve" => {
            if let Err(err) = tokio::fs::create_dir_all(&config.upload_dir).await {
                tracing::error!(
                    "No se pudo preparar directorio de archivos {}: {err}",
                    config.upload_dir.display()
                );
                std::process::exit(1);
            }

            let state = AppState {
                pool,
                config: config.clone(),
                rate_limiter: LoginRateLimiter::default(),
            };

            let app = build_router(state);
            let addr: SocketAddr = config.bind_addr.parse().unwrap_or_else(|_| {
                tracing::error!("BIND_ADDR inválido: {}", config.bind_addr);
                std::process::exit(1);
            });

            tracing::info!("territorio-api escuchando en {addr}");
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .expect("failed to bind TCP listener");

            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown_signal())
                .await
                .expect("server error");
        }
        other => {
            tracing::error!("Comando desconocido: '{other}'. Usa 'serve' o 'bootstrap-admin'.");
            std::process::exit(2);
        }
    }
}

fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health::health))
        .route("/ready", get(health::ready))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/users", get(users::list_users).post(users::create_user))
        .route(
            "/users/{id}",
            get(users::get_user)
                .patch(users::update_user)
                .delete(users::delete_user),
        )
        .route("/users/{id}/reset-password", post(users::reset_password))
        .route(
            "/projects",
            get(projects::list_projects).post(projects::create_project),
        )
        .route(
            "/projects/{id}",
            get(projects::get_project).patch(projects::update_project),
        )
        .route("/projects/{id}/archive", post(projects::archive_project))
        .route("/projects/{id}/clone", post(projects::clone_project))
        .route(
            "/projects/{id}/members",
            get(projects::list_members).post(projects::add_member),
        )
        .route(
            "/projects/{id}/members/{user_id}",
            delete(projects::remove_member),
        );

    Router::new()
        .nest("/api/v1", api)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::csrf_origin_guard,
        ))
        .layer(RequestBodyLimitLayer::new(1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

#[cfg(test)]
mod tests {
    use crate::modules::auth::{
        LoginRateLimiter, generate_session_token, hash_password, hash_token, validate_login_format,
        validate_password_strength, verify_password,
    };

    #[tokio::test]
    async fn password_hash_and_verify_roundtrip() {
        let hash = hash_password("clave-segura-territorio-2026".to_string())
            .await
            .expect("hashing should succeed");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("clave-segura-territorio-2026".to_string(), hash.clone()).await);
        assert!(!verify_password("clave-incorrecta".to_string(), hash).await);
    }

    #[test]
    fn login_and_password_validation_rules() {
        assert_eq!(validate_login_format(" Admin.01 ").unwrap(), "admin.01");
        assert!(validate_login_format("ab").is_err());
        assert!(validate_login_format("bad user!").is_err());
        assert!(validate_password_strength("short123").is_err());
        assert!(validate_password_strength("clave-valida-12").is_ok());
    }

    #[test]
    fn session_token_and_rate_limiter() {
        let (raw, hashed) = generate_session_token();
        assert_ne!(raw, hashed);
        assert_eq!(hash_token(&raw), hashed);

        let rl = LoginRateLimiter::default();
        for _ in 0..10 {
            assert!(rl.check_allowed("ip:user").is_ok());
            rl.record_failure("ip:user");
        }
        assert!(rl.check_allowed("ip:user").is_err());
        rl.clear("ip:user");
        assert!(rl.check_allowed("ip:user").is_ok());
    }
}
