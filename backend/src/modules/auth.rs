use argon2::Argon2;
use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::Json;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::{COOKIE, HOST, ORIGIN, REFERER, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;

pub const SESSION_COOKIE_NAME: &str = "territorio_session";
pub const MIN_PASSWORD_LEN: usize = 12;

// Precomputed dummy Argon2id hash to equalize timing when a login does not exist.
const DUMMY_PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

#[derive(Clone, Debug, Serialize)]
pub struct AuthUser {
    pub id: Uuid,
    pub login: String,
    pub display_name: String,
    pub role: String,
    pub active: bool,
}

impl AuthUser {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }
}

pub struct AdminUser(pub AuthUser);

// shortcut: in-memory login rate limiter resets on restart and is per-instance; move to DB/proxy if scaled horizontally.
#[derive(Clone, Default)]
pub struct LoginRateLimiter {
    attempts: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
}

impl LoginRateLimiter {
    const WINDOW: StdDuration = StdDuration::from_secs(15 * 60);
    const MAX_ACCOUNT_FAILURES: usize = 10;
    const MAX_IP_FAILURES: usize = 40;
    const MAX_KEYS: usize = 5000;

    fn prune_and_cap(map: &mut HashMap<String, Vec<Instant>>, now: Instant) {
        map.retain(|_, list| {
            list.retain(|t| now.duration_since(*t) < Self::WINDOW);
            !list.is_empty()
        });
        if map.len() >= Self::MAX_KEYS {
            let mut by_latest: Vec<(String, Instant)> = map
                .iter()
                .filter_map(|(k, v)| v.last().map(|t| (k.clone(), *t)))
                .collect();
            by_latest.sort_by_key(|(_, t)| *t);
            let remove_count = (map.len() - Self::MAX_KEYS + 1000).min(by_latest.len());
            for (key, _) in by_latest.into_iter().take(remove_count) {
                map.remove(&key);
            }
        }
    }

    pub fn check_allowed(&self, ip: &str, login: &str) -> Result<(), AppError> {
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let ip_key = format!("ip:{ip}");
        let acct_key = format!("acct:{ip}:{login}");

        for (key, limit) in [
            (ip_key, Self::MAX_IP_FAILURES),
            (acct_key, Self::MAX_ACCOUNT_FAILURES),
        ] {
            if let Some(list) = map.get_mut(&key) {
                list.retain(|t| now.duration_since(*t) < Self::WINDOW);
                if list.len() >= limit {
                    return Err(AppError::too_many_requests(
                        "Demasiados intentos fallidos. Espera unos minutos antes de reintentar.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn record_failure(&self, ip: &str, login: &str) {
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if map.len() >= Self::MAX_KEYS {
            Self::prune_and_cap(&mut map, now);
        }
        for key in [format!("ip:{ip}"), format!("acct:{ip}:{login}")] {
            let entry = map.entry(key).or_default();
            entry.retain(|t| now.duration_since(*t) < Self::WINDOW);
            entry.push(now);
        }
    }

    pub fn clear_account(&self, ip: &str, login: &str) {
        let mut map = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(&format!("acct:{ip}:{login}"));
    }
}

pub async fn hash_password(password: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| AppError::internal(format!("argon2 hash error: {e}")))
    })
    .await
    .map_err(AppError::internal)?
}

pub async fn verify_password(password: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || {
        let Ok(parsed) = PasswordHash::new(&hash) else {
            return false;
        };
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
    .await
    .unwrap_or(false)
}

pub fn generate_session_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let raw = URL_SAFE_NO_PAD.encode(bytes);
    let hash = hash_token(&raw);
    (raw, hash)
}

pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
}

pub fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == name && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn build_session_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    let mut cookie = format!(
        "{SESSION_COOKIE_NAME}={token}; HttpOnly; Path=/; SameSite=Lax; Max-Age={max_age_secs}"
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn build_clear_cookie(secure: bool) -> String {
    let mut cookie = format!("{SESSION_COOKIE_NAME}=; HttpOnly; Path=/; SameSite=Lax; Max-Age=0");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

pub fn validate_login_format(login: &str) -> Result<String, AppError> {
    let trimmed = login.trim();
    if trimmed.len() < 3 || trimmed.len() > 64 {
        return Err(AppError::unprocessable(
            "invalid_login",
            "El nombre de usuario debe tener entre 3 y 64 caracteres.",
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
    {
        return Err(AppError::unprocessable(
            "invalid_login",
            "El nombre de usuario solo admite letras, números y . _ - @.",
        ));
    }
    Ok(trimmed.to_lowercase())
}

pub fn validate_password_strength(password: &str) -> Result<(), AppError> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::unprocessable(
            "weak_password",
            format!("La contraseña debe tener al menos {MIN_PASSWORD_LEN} caracteres."),
        ));
    }
    if password.chars().count() > 128 {
        return Err(AppError::unprocessable(
            "invalid_password",
            "La contraseña supera el límite de 128 caracteres.",
        ));
    }
    Ok(())
}

#[derive(FromRow)]
struct SessionUserRow {
    id: Uuid,
    login: String,
    display_name: String,
    role: String,
    active: bool,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = extract_cookie(&parts.headers, SESSION_COOKIE_NAME)
            .ok_or_else(|| AppError::unauthorized("Sesión requerida."))?;
        let token_hash = hash_token(&token);

        let user = sqlx::query_as::<_, SessionUserRow>(
            r#"
            SELECT u.id, u.login, u.display_name, u.role, u.active
            FROM sessions s
            JOIN users u ON u.id = s.user_id
            WHERE s.token_hash = $1
              AND s.revoked_at IS NULL
              AND s.expires_at > now()
              AND u.active = TRUE
            "#,
        )
        .bind(&token_hash)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::unauthorized("Sesión inválida o expirada."))?;

        Ok(AuthUser {
            id: user.id,
            login: user.login,
            display_name: user.display_name,
            role: user.role,
            active: user.active,
        })
    }
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if !user.is_admin() {
            return Err(AppError::forbidden(
                "Esta operación requiere rol de administrador.",
            ));
        }
        Ok(AdminUser(user))
    }
}

pub fn origin_matches(
    origin: &str,
    allowed_origins: &[String],
    host_header: Option<&str>,
    cookie_secure: bool,
) -> bool {
    let normalized = origin.trim().trim_end_matches('/').to_lowercase();
    if allowed_origins
        .iter()
        .any(|a| a.to_lowercase() == normalized)
    {
        return true;
    }
    if let Some(host) = host_header {
        let h = host.trim().to_lowercase();
        if normalized == format!("https://{h}")
            || (!cookie_secure && normalized == format!("http://{h}"))
        {
            return true;
        }
    }
    false
}

pub fn extract_origin_from_referer(referer: &str) -> Option<String> {
    let (scheme, rest) = referer.split_once("://")?;
    let scheme_lower = scheme.trim().to_ascii_lowercase();
    if !matches!(scheme_lower.as_str(), "http" | "https") {
        return None;
    }
    let host_port = rest.split('/').next()?;
    if host_port.is_empty() {
        return None;
    }
    Some(format!("{scheme_lower}://{host_port}"))
}

pub async fn csrf_origin_guard(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let is_mutation = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    if !is_mutation {
        return Ok(next.run(req).await);
    }

    let headers = req.headers();
    if let Some(fetch_site) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        if fetch_site.eq_ignore_ascii_case("cross-site") {
            return Err(AppError::forbidden("Solicitud cross-site rechazada."));
        }
    }

    let host = headers.get(HOST).and_then(|v| v.to_str().ok());
    if let Some(origin) = headers.get(ORIGIN).and_then(|v| v.to_str().ok()) {
        if !origin_matches(
            origin,
            &state.config.allowed_origins,
            host,
            state.config.cookie_secure,
        ) {
            return Err(AppError::forbidden("Origen no autorizado."));
        }
    } else if let Some(referer) = headers.get(REFERER).and_then(|v| v.to_str().ok()) {
        let Some(ref_origin) = extract_origin_from_referer(referer) else {
            return Err(AppError::forbidden("Referrer inválido."));
        };
        if !origin_matches(
            &ref_origin,
            &state.config.allowed_origins,
            host,
            state.config.cookie_secure,
        ) {
            return Err(AppError::forbidden("Referrer no autorizado."));
        }
    }

    Ok(next.run(req).await)
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub login: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct AuthResponse {
    pub user: AuthUser,
}

#[derive(FromRow)]
struct LoginUserRow {
    id: Uuid,
    login: String,
    display_name: String,
    password_hash: String,
    role: String,
    active: bool,
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<Response, AppError> {
    let normalized_login = payload.login.trim().to_lowercase();
    if normalized_login.is_empty() || payload.password.is_empty() {
        return Err(AppError::bad_request(
            "missing_credentials",
            "Debes ingresar usuario y contraseña.",
        ));
    }

    let client_ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.rsplit(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "direct".to_string());
    state
        .rate_limiter
        .check_allowed(&client_ip, &normalized_login)?;

    let maybe_user = sqlx::query_as::<_, LoginUserRow>(
        r#"
        SELECT id, login, display_name, password_hash, role, active
        FROM users
        WHERE lower(login) = $1
        "#,
    )
    .bind(&normalized_login)
    .fetch_optional(&state.pool)
    .await?;

    let valid_user = match maybe_user {
        Some(row) => {
            let password_ok = verify_password(payload.password, row.password_hash.clone()).await;
            if password_ok && row.active {
                Some(row)
            } else {
                None
            }
        }
        None => {
            let _ = verify_password(payload.password, DUMMY_PASSWORD_HASH.to_string()).await;
            None
        }
    };

    let Some(user) = valid_user else {
        state
            .rate_limiter
            .record_failure(&client_ip, &normalized_login);
        return Err(AppError::unauthorized("Credenciales inválidas."));
    };

    state
        .rate_limiter
        .clear_account(&client_ip, &normalized_login);

    let (raw_token, token_hash) = generate_session_token();
    let ttl_secs = state.config.session_ttl_hours * 3600;
    let expires_at = Utc::now() + Duration::seconds(ttl_secs);

    sqlx::query(
        r#"
        DELETE FROM sessions
        WHERE expires_at < now() - interval '7 days'
           OR (user_id = $1 AND expires_at < now())
        "#,
    )
    .bind(user.id)
    .execute(&state.pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO sessions (user_id, token_hash, expires_at)
        VALUES ($1, $2, $3)
        "#,
    )
    .bind(user.id)
    .bind(&token_hash)
    .bind(expires_at)
    .execute(&state.pool)
    .await?;

    let cookie_val = build_session_cookie(&raw_token, ttl_secs, state.config.cookie_secure);
    let mut resp = (
        StatusCode::OK,
        Json(AuthResponse {
            user: AuthUser {
                id: user.id,
                login: user.login,
                display_name: user.display_name,
                role: user.role,
                active: user.active,
            },
        }),
    )
        .into_response();

    if let Ok(hv) = HeaderValue::from_str(&cookie_val) {
        resp.headers_mut().append(SET_COOKIE, hv);
    }

    Ok(resp)
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Some(token) = extract_cookie(&headers, SESSION_COOKIE_NAME) {
        let token_hash = hash_token(&token);
        sqlx::query(
            r#"
            UPDATE sessions
            SET revoked_at = now()
            WHERE token_hash = $1 AND revoked_at IS NULL
            "#,
        )
        .bind(&token_hash)
        .execute(&state.pool)
        .await?;
    }

    let clear_cookie = build_clear_cookie(state.config.cookie_secure);
    let mut resp = (StatusCode::OK, Json(json!({ "ok": true }))).into_response();
    if let Ok(hv) = HeaderValue::from_str(&clear_cookie) {
        resp.headers_mut().append(SET_COOKIE, hv);
    }
    Ok(resp)
}

pub async fn me(user: AuthUser) -> Json<AuthResponse> {
    Json(AuthResponse { user })
}

pub async fn bootstrap_admin(pool: &PgPool) -> Result<(), String> {
    let existing_admin: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'admin' AND active = TRUE)",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Error consultando administradores existentes: {e}"))?;

    if existing_admin {
        tracing::info!("Ya existe al menos un administrador activo; bootstrap omitido.");
        return Ok(());
    }

    let raw_login = std::env::var("BOOTSTRAP_ADMIN_LOGIN").map_err(|_| {
        "BOOTSTRAP_ADMIN_LOGIN es obligatorio para crear el administrador inicial.".to_string()
    })?;
    let password = std::env::var("BOOTSTRAP_ADMIN_PASSWORD").map_err(|_| {
        "BOOTSTRAP_ADMIN_PASSWORD es obligatorio para crear el administrador inicial.".to_string()
    })?;
    let display_name = std::env::var("BOOTSTRAP_ADMIN_NAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Administración Territorio".to_string());

    let login = validate_login_format(&raw_login).map_err(|e| e.message)?;
    validate_password_strength(&password).map_err(|e| e.message)?;
    let password_hash = hash_password(password).await.map_err(|e| e.message)?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("Error iniciando transacción: {e}"))?;

    sqlx::query("SELECT pg_advisory_xact_lock(7372401)")
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Error adquiriendo bloqueo de bootstrap: {e}"))?;

    // Re-check inside serialized advisory lock to avoid concurrent double-bootstrap.
    let recheck: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'admin' AND active = TRUE)",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| format!("Error verificando administradores: {e}"))?;

    if recheck {
        tracing::info!("Ya existe un administrador activo; bootstrap omitido.");
        return Ok(());
    }

    let admin_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (login, display_name, password_hash, role, active)
        VALUES ($1, $2, $3, 'admin', TRUE)
        RETURNING id
        "#,
    )
    .bind(&login)
    .bind(&display_name)
    .bind(&password_hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| format!("No se pudo crear el administrador inicial: {e}"))?;

    record_audit(
        &mut *tx,
        None,
        "user.bootstrap_admin",
        "user",
        Some(admin_id),
        json!({ "login": login }),
    )
    .await
    .map_err(|e| e.message)?;

    tx.commit()
        .await
        .map_err(|e| format!("Error confirmando bootstrap: {e}"))?;

    tracing::info!("Administrador inicial creado correctamente: login={login}, id={admin_id}");
    Ok(())
}
