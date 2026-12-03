use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;
use crate::modules::auth::{AdminUser, AuthUser};

#[derive(Serialize, FromRow)]
pub struct ProjectDto {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub status: String,
    pub config: Value,
    pub member_count: i64,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct ProjectsListResponse {
    pub projects: Vec<ProjectDto>,
}

#[derive(Serialize, FromRow)]
pub struct ProjectMemberDto {
    pub user_id: Uuid,
    pub login: String,
    pub display_name: String,
    pub role: String,
    pub active: bool,
    pub assigned_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct ProjectMembersResponse {
    pub project_id: Uuid,
    pub members: Vec<ProjectMemberDto>,
}

#[derive(Deserialize)]
pub struct ProjectListQuery {
    pub status: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateProjectRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub status: Option<String>,
    pub config: Option<Value>,
}

#[derive(Deserialize)]
pub struct UpdateProjectRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub config: Option<Value>,
}

#[derive(Deserialize, Default)]
pub struct CloneProjectRequest {
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub struct AddMemberRequest {
    pub user_id: Uuid,
}

fn validate_project_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.chars().count() < 2 || trimmed.chars().count() > 160 {
        return Err(AppError::unprocessable(
            "invalid_project_name",
            "El nombre del proyecto debe tener entre 2 y 160 caracteres.",
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_description(description: &str) -> Result<String, AppError> {
    let trimmed = description.trim();
    if trimmed.chars().count() > 2000 {
        return Err(AppError::unprocessable(
            "invalid_description",
            "La descripción no puede superar los 2000 caracteres.",
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_status(status: &str) -> Result<&'static str, AppError> {
    match status.trim() {
        "draft" => Ok("draft"),
        "active" => Ok("active"),
        "archived" => Ok("archived"),
        _ => Err(AppError::unprocessable(
            "invalid_status",
            "El estado debe ser 'draft', 'active' o 'archived'.",
        )),
    }
}

pub struct ProjectAccess {
    pub status: String,
    pub config: Value,
}

pub async fn ensure_project_access(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    project_id: Uuid,
) -> Result<ProjectAccess, AppError> {
    let row: Option<(String, Value)> =
        sqlx::query_as("SELECT status, config FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_optional(pool)
            .await?;

    let Some((status, config)) = row else {
        return Err(AppError::not_found("Proyecto no encontrado."));
    };

    if !user.is_admin() {
        let is_member: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM project_members WHERE project_id = $1 AND user_id = $2)",
        )
        .bind(project_id)
        .bind(user.id)
        .fetch_one(pool)
        .await?;

        if !is_member {
            return Err(AppError::forbidden("No tienes acceso a este proyecto."));
        }
    }

    Ok(ProjectAccess { status, config })
}

pub fn merge_and_validate_project_config(
    existing: Option<&Value>,
    incoming: Option<Value>,
) -> Result<Value, AppError> {
    let mut base = match existing.and_then(Value::as_object) {
        Some(map) => map.clone(),
        None => serde_json::Map::new(),
    };

    match incoming {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (k, v) in map {
                base.insert(k, v);
            }
        }
        Some(_) => {
            return Err(AppError::unprocessable(
                "invalid_config",
                "La configuración del proyecto debe ser un objeto JSON.",
            ));
        }
    }

    if base.len() > 32 {
        return Err(AppError::unprocessable(
            "invalid_config",
            "La configuración supera el máximo de 32 claves permitidas.",
        ));
    }

    let mode = match base.get("participation_mode") {
        None => "both",
        Some(Value::String(s)) if matches!(s.as_str(), "both" | "survey_only" | "map_only") => {
            s.as_str()
        }
        Some(_) => {
            return Err(AppError::unprocessable(
                "invalid_participation_mode",
                "La modalidad debe ser 'both', 'survey_only' o 'map_only'.",
            ));
        }
    };
    base.insert("participation_mode".to_string(), json!(mode));

    let allow_anon = match base.get("allow_anonymous") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(AppError::unprocessable(
                "invalid_allow_anonymous",
                "El campo allow_anonymous debe ser booleano.",
            ));
        }
    };
    base.insert("allow_anonymous".to_string(), json!(allow_anon));

    if let Some(fields_val) = base.get("voluntary_fields") {
        let Some(arr) = fields_val.as_array() else {
            return Err(AppError::unprocessable(
                "invalid_voluntary_fields",
                "voluntary_fields debe ser un arreglo de nombres de campo.",
            ));
        };
        if arr.len() > 10
            || !arr.iter().all(|v| {
                v.as_str()
                    .map(|s| !s.trim().is_empty() && s.trim().len() <= 64)
                    .unwrap_or(false)
            })
        {
            return Err(AppError::unprocessable(
                "invalid_voluntary_fields",
                "voluntary_fields admite hasta 10 campos de texto válidos.",
            ));
        }
    }

    if let Some(map_val) = base.get("map") {
        let Some(map_obj) = map_val.as_object() else {
            return Err(AppError::unprocessable(
                "invalid_map_config",
                "config.map debe ser un objeto JSON.",
            ));
        };
        if let Some(center) = map_obj.get("center") {
            let Some(arr) = center.as_array() else {
                return Err(AppError::unprocessable(
                    "invalid_map_config",
                    "config.map.center debe ser [longitud, latitud].",
                ));
            };
            if arr.len() != 2
                || arr[0]
                    .as_f64()
                    .map(|v| !(-180.0..=180.0).contains(&v))
                    .unwrap_or(true)
                || arr[1]
                    .as_f64()
                    .map(|v| !(-90.0..=90.0).contains(&v))
                    .unwrap_or(true)
            {
                return Err(AppError::unprocessable(
                    "invalid_map_config",
                    "config.map.center tiene coordenadas inválidas.",
                ));
            }
        }
        if let Some(zoom) = map_obj.get("zoom") {
            if zoom
                .as_f64()
                .map(|z| !(1.0..=20.0).contains(&z))
                .unwrap_or(true)
            {
                return Err(AppError::unprocessable(
                    "invalid_map_config",
                    "config.map.zoom debe estar entre 1 y 20.",
                ));
            }
        }
    }

    Ok(Value::Object(base))
}

pub async fn list_projects(
    user: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ProjectListQuery>,
) -> Result<Json<ProjectsListResponse>, AppError> {
    let status_filter = match &query.status {
        Some(s) if !s.trim().is_empty() => Some(validate_status(s)?),
        _ => None,
    };

    let projects = if user.is_admin() {
        sqlx::query_as::<_, ProjectDto>(
            r#"
            SELECT
                p.id,
                p.name,
                p.description,
                p.status,
                p.config,
                COUNT(pm.user_id)::bigint AS member_count,
                p.archived_at,
                p.created_at,
                p.updated_at
            FROM projects p
            LEFT JOIN project_members pm ON pm.project_id = p.id
            WHERE ($1::text IS NULL OR p.status = $1)
            GROUP BY p.id
            ORDER BY
                CASE p.status WHEN 'active' THEN 0 WHEN 'draft' THEN 1 ELSE 2 END,
                p.created_at DESC
            LIMIT 200
            "#,
        )
        .bind(status_filter)
        .fetch_all(&state.pool)
        .await?
    } else {
        sqlx::query_as::<_, ProjectDto>(
            r#"
            SELECT
                p.id,
                p.name,
                p.description,
                p.status,
                p.config,
                (SELECT COUNT(*)::bigint FROM project_members pm2 WHERE pm2.project_id = p.id) AS member_count,
                p.archived_at,
                p.created_at,
                p.updated_at
            FROM projects p
            INNER JOIN project_members pm
                ON pm.project_id = p.id AND pm.user_id = $1
            WHERE ($2::text IS NULL OR p.status = $2)
            ORDER BY
                CASE p.status WHEN 'active' THEN 0 WHEN 'draft' THEN 1 ELSE 2 END,
                p.created_at DESC
            LIMIT 200
            "#,
        )
        .bind(user.id)
        .bind(status_filter)
        .fetch_all(&state.pool)
        .await?
    };

    Ok(Json(ProjectsListResponse { projects }))
}

pub async fn get_project(
    user: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ProjectDto>, AppError> {
    if !user.is_admin() {
        let is_member: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM project_members WHERE project_id = $1 AND user_id = $2)",
        )
        .bind(id)
        .bind(user.id)
        .fetch_one(&state.pool)
        .await?;

        if !is_member {
            return Err(AppError::forbidden("No tienes acceso a este proyecto."));
        }
    }

    let project = fetch_project_dto(&state.pool, id).await?;
    Ok(Json(project))
}

pub async fn create_project(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateProjectRequest>,
) -> Result<(StatusCode, Json<ProjectDto>), AppError> {
    let name = validate_project_name(&payload.name)?;
    let description = validate_description(&payload.description)?;
    let status = match &payload.status {
        Some(s) => validate_status(s)?,
        None => "draft",
    };
    let config = merge_and_validate_project_config(None, payload.config)?;
    let archived_at = if status == "archived" {
        Some(Utc::now())
    } else {
        None
    };

    let mut tx = state.pool.begin().await?;
    let project_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO projects (name, description, status, config, created_by, archived_at)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(&name)
    .bind(&description)
    .bind(status)
    .bind(&config)
    .bind(admin.id)
    .bind(archived_at)
    .fetch_one(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "project.created",
        "project",
        Some(project_id),
        json!({ "name": name, "status": status }),
    )
    .await?;

    tx.commit().await?;

    let project = fetch_project_dto(&state.pool, project_id).await?;
    Ok((StatusCode::CREATED, Json(project)))
}

#[derive(FromRow)]
struct CurrentProjectRow {
    name: String,
    description: String,
    status: String,
    config: Value,
    archived_at: Option<DateTime<Utc>>,
}

pub async fn update_project(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateProjectRequest>,
) -> Result<Json<ProjectDto>, AppError> {
    let mut tx = state.pool.begin().await?;

    let current = sqlx::query_as::<_, CurrentProjectRow>(
        "SELECT name, description, status, config, archived_at FROM projects WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Proyecto no encontrado."))?;

    let name = match &payload.name {
        Some(n) => validate_project_name(n)?,
        None => current.name,
    };
    let description = match &payload.description {
        Some(d) => validate_description(d)?,
        None => current.description,
    };
    let status = match &payload.status {
        Some(s) => validate_status(s)?.to_string(),
        None => current.status,
    };
    let config = match payload.config {
        Some(c) => merge_and_validate_project_config(Some(&current.config), Some(c))?,
        None => current.config,
    };
    let archived_at = if status == "archived" {
        Some(current.archived_at.unwrap_or_else(Utc::now))
    } else {
        None
    };

    sqlx::query(
        r#"
        UPDATE projects
        SET name = $2, description = $3, status = $4, config = $5, archived_at = $6, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(id)
    .bind(&name)
    .bind(&description)
    .bind(&status)
    .bind(&config)
    .bind(archived_at)
    .execute(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "project.updated",
        "project",
        Some(id),
        json!({ "name": name, "status": status }),
    )
    .await?;

    tx.commit().await?;

    let project = fetch_project_dto(&state.pool, id).await?;
    Ok(Json(project))
}

pub async fn archive_project(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ProjectDto>, AppError> {
    let mut tx = state.pool.begin().await?;
    let updated = sqlx::query(
        r#"
        UPDATE projects
        SET status = 'archived', archived_at = COALESCE(archived_at, now()), updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(AppError::not_found("Proyecto no encontrado."));
    }

    record_audit(
        &mut *tx,
        Some(admin.id),
        "project.archived",
        "project",
        Some(id),
        json!({}),
    )
    .await?;

    tx.commit().await?;

    let project = fetch_project_dto(&state.pool, id).await?;
    Ok(Json(project))
}

#[derive(FromRow)]
struct CloneSourceRow {
    name: String,
    description: String,
    config: Value,
}

pub async fn clone_project(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    payload: Option<Json<CloneProjectRequest>>,
) -> Result<(StatusCode, Json<ProjectDto>), AppError> {
    let custom_name = payload.and_then(|Json(p)| p.name);

    let mut tx = state.pool.begin().await?;
    let source = sqlx::query_as::<_, CloneSourceRow>(
        "SELECT name, description, config FROM projects WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Proyecto de origen no encontrado."))?;

    let truncated_base: String = source.name.chars().take(152).collect();
    let default_clone_name = format!("{truncated_base} (copia)");
    let raw_name = custom_name.unwrap_or(default_clone_name);
    let clone_name = validate_project_name(&raw_name)?;

    // Clones basic project settings and optional boundary only; never copies members, submissions, photos or audit history.
    let new_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO projects (name, description, status, config, area_geom, created_by)
        SELECT $1, $2, 'draft', $3, area_geom, $4
        FROM projects
        WHERE id = $5
        RETURNING id
        "#,
    )
    .bind(&clone_name)
    .bind(&source.description)
    .bind(&source.config)
    .bind(admin.id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "project.cloned",
        "project",
        Some(new_id),
        json!({ "source_project_id": id, "copied": ["config", "area_geom"] }),
    )
    .await?;

    tx.commit().await?;

    let project = fetch_project_dto(&state.pool, new_id).await?;
    Ok((StatusCode::CREATED, Json(project)))
}

pub async fn list_members(
    AdminUser(_admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<ProjectMembersResponse>, AppError> {
    ensure_project_exists(&state.pool, project_id).await?;

    let members = sqlx::query_as::<_, ProjectMemberDto>(
        r#"
        SELECT
            u.id AS user_id,
            u.login,
            u.display_name,
            u.role,
            u.active,
            pm.created_at AS assigned_at
        FROM project_members pm
        JOIN users u ON u.id = pm.user_id
        WHERE pm.project_id = $1
        ORDER BY u.display_name ASC
        "#,
    )
    .bind(project_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(ProjectMembersResponse {
        project_id,
        members,
    }))
}

pub async fn add_member(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Json(payload): Json<AddMemberRequest>,
) -> Result<(StatusCode, Json<ProjectMembersResponse>), AppError> {
    let mut tx = state.pool.begin().await?;

    let project_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id = $1)")
            .bind(project_id)
            .fetch_one(&mut *tx)
            .await?;
    if !project_exists {
        return Err(AppError::not_found("Proyecto no encontrado."));
    }

    let user_active: Option<bool> = sqlx::query_scalar("SELECT active FROM users WHERE id = $1")
        .bind(payload.user_id)
        .fetch_optional(&mut *tx)
        .await?;
    match user_active {
        None => return Err(AppError::not_found("Cuenta de usuario no encontrada.")),
        Some(false) => {
            return Err(AppError::unprocessable(
                "inactive_user",
                "No se puede asignar una cuenta desactivada al proyecto.",
            ));
        }
        Some(true) => {}
    }

    let insert_res = sqlx::query(
        r#"
        INSERT INTO project_members (project_id, user_id, assigned_by)
        VALUES ($1, $2, $3)
        ON CONFLICT (project_id, user_id) DO NOTHING
        "#,
    )
    .bind(project_id)
    .bind(payload.user_id)
    .bind(admin.id)
    .execute(&mut *tx)
    .await?;

    if insert_res.rows_affected() > 0 {
        record_audit(
            &mut *tx,
            Some(admin.id),
            "project.member_added",
            "project",
            Some(project_id),
            json!({ "user_id": payload.user_id }),
        )
        .await?;
    }

    tx.commit().await?;

    let resp = list_members(AdminUser(admin), State(state), Path(project_id)).await?;
    Ok((StatusCode::CREATED, resp))
}

pub async fn remove_member(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, user_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<ProjectMembersResponse>, AppError> {
    let mut tx = state.pool.begin().await?;

    let res = sqlx::query("DELETE FROM project_members WHERE project_id = $1 AND user_id = $2")
        .bind(project_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    if res.rows_affected() > 0 {
        record_audit(
            &mut *tx,
            Some(admin.id),
            "project.member_removed",
            "project",
            Some(project_id),
            json!({ "user_id": user_id }),
        )
        .await?;
    }

    tx.commit().await?;

    list_members(AdminUser(admin), State(state), Path(project_id)).await
}

async fn ensure_project_exists(pool: &sqlx::PgPool, id: Uuid) -> Result<(), AppError> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id = $1)")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(AppError::not_found("Proyecto no encontrado."));
    }
    Ok(())
}

async fn fetch_project_dto(pool: &sqlx::PgPool, id: Uuid) -> Result<ProjectDto, AppError> {
    sqlx::query_as::<_, ProjectDto>(
        r#"
        SELECT
            p.id,
            p.name,
            p.description,
            p.status,
            p.config,
            COUNT(pm.user_id)::bigint AS member_count,
            p.archived_at,
            p.created_at,
            p.updated_at
        FROM projects p
        LEFT JOIN project_members pm ON pm.project_id = p.id
        WHERE p.id = $1
        GROUP BY p.id
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("Proyecto no encontrado."))
}
