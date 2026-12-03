use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;
use crate::modules::auth::{
    AdminUser, hash_password, validate_login_format, validate_password_strength,
};

#[derive(Serialize, FromRow)]
pub struct UserDto {
    pub id: Uuid,
    pub login: String,
    pub display_name: String,
    pub role: String,
    pub active: bool,
    pub project_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
pub struct UserProjectRef {
    pub project_id: Uuid,
    pub project_name: String,
    pub project_status: String,
}

#[derive(Serialize)]
pub struct UserDetailResponse {
    pub user: UserDto,
    pub projects: Vec<UserProjectRef>,
}

#[derive(Serialize)]
pub struct UsersListResponse {
    pub users: Vec<UserDto>,
}

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub login: String,
    pub display_name: String,
    pub password: String,
    pub role: String,
    #[serde(default = "default_true")]
    pub active: bool,
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub login: Option<String>,
    pub display_name: Option<String>,
    pub role: Option<String>,
    pub active: Option<bool>,
}

#[derive(Deserialize)]
pub struct ResetPasswordRequest {
    pub password: String,
}

#[derive(Serialize)]
pub struct DeleteUserResponse {
    pub action: &'static str,
    pub message: String,
    pub id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<UserDto>,
}

fn default_true() -> bool {
    true
}

fn validate_role(role: &str) -> Result<&'static str, AppError> {
    match role.trim() {
        "admin" => Ok("admin"),
        "facilitator" => Ok("facilitator"),
        _ => Err(AppError::unprocessable(
            "invalid_role",
            "El rol debe ser 'admin' o 'facilitator'.",
        )),
    }
}

fn validate_display_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 {
        return Err(AppError::unprocessable(
            "invalid_display_name",
            "El nombre visible debe tener entre 1 y 120 caracteres.",
        ));
    }
    Ok(trimmed.to_string())
}

pub async fn list_users(
    AdminUser(_admin): AdminUser,
    State(state): State<AppState>,
) -> Result<Json<UsersListResponse>, AppError> {
    let users = sqlx::query_as::<_, UserDto>(
        r#"
        SELECT
            u.id,
            u.login,
            u.display_name,
            u.role,
            u.active,
            COUNT(pm.project_id)::bigint AS project_count,
            u.created_at,
            u.updated_at
        FROM users u
        LEFT JOIN project_members pm ON pm.user_id = u.id
        GROUP BY u.id
        ORDER BY (u.role = 'admin') DESC, u.active DESC, u.created_at DESC
        LIMIT 200
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(UsersListResponse { users }))
}

pub async fn get_user(
    AdminUser(_admin): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<UserDetailResponse>, AppError> {
    let user = fetch_user_dto(&state.pool, id).await?;
    let projects = sqlx::query_as::<_, UserProjectRef>(
        r#"
        SELECT p.id AS project_id, p.name AS project_name, p.status AS project_status
        FROM project_members pm
        JOIN projects p ON p.id = pm.project_id
        WHERE pm.user_id = $1
        ORDER BY p.name ASC
        "#,
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(UserDetailResponse { user, projects }))
}

pub async fn create_user(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserDto>), AppError> {
    let login = validate_login_format(&payload.login)?;
    let display_name = validate_display_name(&payload.display_name)?;
    let role = validate_role(&payload.role)?;
    validate_password_strength(&payload.password)?;

    let password_hash = hash_password(payload.password).await?;

    let mut tx = state.pool.begin().await?;
    let new_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (login, display_name, password_hash, role, active)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id
        "#,
    )
    .bind(&login)
    .bind(&display_name)
    .bind(&password_hash)
    .bind(role)
    .bind(payload.active)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505") => AppError::conflict(
            "login_taken",
            "Ya existe una cuenta con ese nombre de usuario.",
        ),
        _ => AppError::from(e),
    })?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "user.created",
        "user",
        Some(new_id),
        json!({ "login": login, "role": role, "active": payload.active }),
    )
    .await?;

    tx.commit().await?;

    let user = fetch_user_dto(&state.pool, new_id).await?;
    Ok((StatusCode::CREATED, Json(user)))
}

#[derive(FromRow)]
struct CurrentUserRow {
    id: Uuid,
    login: String,
    display_name: String,
    role: String,
    active: bool,
}

pub async fn update_user(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateUserRequest>,
) -> Result<Json<UserDto>, AppError> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(7372402)")
        .execute(&mut *tx)
        .await?;

    let current = sqlx::query_as::<_, CurrentUserRow>(
        r#"
        SELECT id, login, display_name, role, active
        FROM users
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Cuenta no encontrada."))?;

    let new_login = match &payload.login {
        Some(l) => validate_login_format(l)?,
        None => current.login.clone(),
    };
    let new_display_name = match &payload.display_name {
        Some(n) => validate_display_name(n)?,
        None => current.display_name.clone(),
    };
    let new_role = match &payload.role {
        Some(r) => validate_role(r)?.to_string(),
        None => current.role.clone(),
    };
    let new_active = payload.active.unwrap_or(current.active);

    let was_active_admin = current.role == "admin" && current.active;
    let will_be_active_admin = new_role == "admin" && new_active;

    if was_active_admin && !will_be_active_admin {
        let active_admins: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM users WHERE role = 'admin' AND active = TRUE FOR UPDATE",
        )
        .fetch_all(&mut *tx)
        .await?;

        if active_admins.len() <= 1 {
            return Err(AppError::conflict(
                "last_active_admin",
                "No se puede desactivar ni cambiar el rol del último administrador activo.",
            ));
        }
    }

    sqlx::query(
        r#"
        UPDATE users
        SET login = $2, display_name = $3, role = $4, active = $5, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(current.id)
    .bind(&new_login)
    .bind(&new_display_name)
    .bind(&new_role)
    .bind(new_active)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505") => AppError::conflict(
            "login_taken",
            "Ya existe una cuenta con ese nombre de usuario.",
        ),
        _ => AppError::from(e),
    })?;

    let must_revoke_sessions = !new_active || new_role != current.role;
    if must_revoke_sessions {
        sqlx::query(
            "UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    }

    record_audit(
        &mut *tx,
        Some(admin.id),
        "user.updated",
        "user",
        Some(current.id),
        json!({
            "role": new_role,
            "active": new_active,
            "sessions_revoked": must_revoke_sessions
        }),
    )
    .await?;

    tx.commit().await?;

    let updated = fetch_user_dto(&state.pool, id).await?;
    Ok(Json(updated))
}

pub async fn reset_password(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(payload): Json<ResetPasswordRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_password_strength(&payload.password)?;
    let password_hash = hash_password(payload.password).await?;

    let mut tx = state.pool.begin().await?;
    let updated = sqlx::query(
        r#"
        UPDATE users
        SET password_hash = $2, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(id)
    .bind(&password_hash)
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::not_found("Cuenta no encontrada."));
    }

    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "user.password_reset",
        "user",
        Some(id),
        json!({ "sessions_revoked": true }),
    )
    .await?;

    tx.commit().await?;

    Ok(Json(json!({
        "ok": true,
        "message": "Contraseña actualizada y sesiones anteriores revocadas."
    })))
}

pub async fn delete_user(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<DeleteUserResponse>, AppError> {
    if id == admin.id {
        return Err(AppError::conflict(
            "cannot_delete_self",
            "No puedes eliminar ni desactivar tu propia cuenta desde esta acción.",
        ));
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(7372402)")
        .execute(&mut *tx)
        .await?;

    let current = sqlx::query_as::<_, CurrentUserRow>(
        r#"
        SELECT id, login, display_name, role, active
        FROM users
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Cuenta no encontrada."))?;

    if current.role == "admin" && current.active {
        let active_admins: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM users WHERE role = 'admin' AND active = TRUE FOR UPDATE",
        )
        .fetch_all(&mut *tx)
        .await?;

        if active_admins.len() <= 1 {
            return Err(AppError::conflict(
                "last_active_admin",
                "No se puede eliminar ni desactivar al último administrador activo.",
            ));
        }
    }

    sqlx::query("SAVEPOINT sp_delete_user")
        .execute(&mut *tx)
        .await?;

    let delete_res = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await;

    match delete_res {
        Ok(_) => {
            sqlx::query("RELEASE SAVEPOINT sp_delete_user")
                .execute(&mut *tx)
                .await?;

            record_audit(
                &mut *tx,
                Some(admin.id),
                "user.deleted",
                "user",
                Some(id),
                json!({ "login": current.login }),
            )
            .await?;

            tx.commit().await?;

            Ok(Json(DeleteUserResponse {
                action: "deleted",
                message: "Cuenta sin referencias eliminada definitivamente.".to_string(),
                id,
                user: None,
            }))
        }
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23503") => {
            sqlx::query("ROLLBACK TO SAVEPOINT sp_delete_user")
                .execute(&mut *tx)
                .await?;
            sqlx::query("RELEASE SAVEPOINT sp_delete_user")
                .execute(&mut *tx)
                .await?;

            sqlx::query("UPDATE users SET active = FALSE, updated_at = now() WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;

            sqlx::query(
                "UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;

            record_audit(
                &mut *tx,
                Some(admin.id),
                "user.deactivated_referenced",
                "user",
                Some(id),
                json!({ "reason": "has_references" }),
            )
            .await?;

            tx.commit().await?;

            let user = fetch_user_dto(&state.pool, id).await?;
            Ok(Json(DeleteUserResponse {
                action: "deactivated",
                message: "La cuenta tiene referencias históricas o de proyectos; se desactivó y se revocaron sus sesiones para preservar la integridad.".to_string(),
                id,
                user: Some(user),
            }))
        }
        Err(err) => Err(AppError::from(err)),
    }
}

async fn fetch_user_dto(pool: &sqlx::PgPool, id: Uuid) -> Result<UserDto, AppError> {
    sqlx::query_as::<_, UserDto>(
        r#"
        SELECT
            u.id,
            u.login,
            u.display_name,
            u.role,
            u.active,
            COUNT(pm.project_id)::bigint AS project_count,
            u.created_at,
            u.updated_at
        FROM users u
        LEFT JOIN project_members pm ON pm.user_id = u.id
        WHERE u.id = $1
        GROUP BY u.id
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("Cuenta no encontrada."))
}
