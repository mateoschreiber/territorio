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

pub const DEFAULT_MAP_CENTER: [f64; 2] = [-55.8569, -27.3334];
pub const DEFAULT_MAP_ZOOM: f64 = 14.0;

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
        if let Some(basemap) = map_obj.get("basemap") {
            if basemap
                .as_str()
                .map(|b| !matches!(b, "vibrant" | "streets" | "satellite" | "editorial"))
                .unwrap_or(true)
            {
                return Err(AppError::unprocessable(
                    "invalid_map_config",
                    "config.map.basemap debe ser 'vibrant', 'streets' o 'satellite'.",
                ));
            }
        }
    } else {
        base.insert(
            "map".to_string(),
            json!({ "center": DEFAULT_MAP_CENTER, "zoom": DEFAULT_MAP_ZOOM }),
        );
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

#[derive(Serialize, FromRow)]
pub struct PublishedFormSummary {
    pub form_id: Uuid,
    pub form_version_id: Uuid,
    pub title: String,
    pub version_number: i32,
}

#[derive(Serialize, FromRow)]
pub struct RecentSubmissionSummary {
    pub id: Uuid,
    pub seq_number: i32,
    #[sqlx(skip)]
    pub code: String,
    pub label: String,
    pub status: String,
    pub participation_mode: String,
    pub form_title: Option<String>,
    pub feature_count: i64,
    pub updated_at: DateTime<Utc>,
    pub facilitator_name: String,
}

#[derive(Serialize)]
pub struct ProjectSummaryResponse {
    pub project_id: Uuid,
    pub submissions_total: i64,
    pub submissions_finalized: i64,
    pub submissions_draft: i64,
    pub surveys_count: i64,
    pub features_count: i64,
    pub photos_count: i64,
    pub published_form: Option<PublishedFormSummary>,
    pub recent_submissions: Vec<RecentSubmissionSummary>,
}

#[derive(FromRow)]
struct SummaryCountsRow {
    submissions_total: i64,
    submissions_finalized: i64,
    submissions_draft: i64,
    surveys_count: i64,
}

pub async fn project_summary(
    user: AuthUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<ProjectSummaryResponse>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;
    let is_admin = user.is_admin();

    let counts = sqlx::query_as::<_, SummaryCountsRow>(
        r#"
        SELECT
            COUNT(s.id) FILTER (WHERE s.status <> 'archived')::bigint AS submissions_total,
            COUNT(s.id) FILTER (WHERE s.status IN ('finalized', 'reviewed'))::bigint AS submissions_finalized,
            COUNT(s.id) FILTER (WHERE s.status = 'draft')::bigint AS submissions_draft,
            COUNT(sr.id) FILTER (WHERE sr.started = TRUE AND s.status <> 'archived')::bigint AS surveys_count
        FROM submissions s
        LEFT JOIN survey_responses sr ON sr.submission_id = s.id
        WHERE s.project_id = $1
          AND ($2::boolean OR s.status <> 'draft' OR s.facilitator_id = $3)
        "#,
    )
    .bind(project_id)
    .bind(is_admin)
    .bind(user.id)
    .fetch_one(&state.pool)
    .await?;

    let features_count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(gf.id)::bigint
        FROM geo_features gf
        JOIN submissions s ON s.id = gf.submission_id AND s.project_id = gf.project_id
        WHERE gf.project_id = $1
          AND s.status <> 'archived'
          AND ($2::boolean OR s.status <> 'draft' OR s.facilitator_id = $3)
        "#,
    )
    .bind(project_id)
    .bind(is_admin)
    .bind(user.id)
    .fetch_one(&state.pool)
    .await?;

    let photos_count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(DISTINCT f.id)::bigint
        FROM files f
        WHERE f.project_id = $1
          AND (
              EXISTS(
                  SELECT 1
                  FROM feature_files ff
                  JOIN geo_features gf ON gf.id = ff.feature_id AND gf.project_id = ff.project_id
                  JOIN submissions s ON s.id = gf.submission_id AND s.project_id = gf.project_id
                  WHERE ff.file_id = f.id
                    AND s.status <> 'archived'
                    AND ($2::boolean OR s.status <> 'draft' OR s.facilitator_id = $3)
              )
              OR EXISTS(
                  SELECT 1
                  FROM response_files rf
                  JOIN submissions s ON s.id = rf.submission_id AND s.project_id = rf.project_id
                  WHERE rf.file_id = f.id
                    AND s.status <> 'archived'
                    AND ($2::boolean OR s.status <> 'draft' OR s.facilitator_id = $3)
              )
          )
        "#,
    )
    .bind(project_id)
    .bind(is_admin)
    .bind(user.id)
    .fetch_one(&state.pool)
    .await?;

    let published_form = sqlx::query_as::<_, PublishedFormSummary>(
        r#"
        SELECT
            fv.form_id,
            fv.id AS form_version_id,
            f.title,
            fv.version_number
        FROM form_versions fv
        JOIN forms f ON f.id = fv.form_id AND f.project_id = fv.project_id
        WHERE fv.project_id = $1 AND fv.status = 'published'
        ORDER BY fv.published_at DESC NULLS LAST, fv.created_at DESC
        LIMIT 1
        "#,
    )
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?;

    let mut recent_submissions = sqlx::query_as::<_, RecentSubmissionSummary>(
        r#"
        SELECT
            s.id,
            s.seq_number,
            s.label,
            s.status,
            s.participation_mode,
            f.title AS form_title,
            (SELECT COUNT(*)::bigint FROM geo_features gf WHERE gf.submission_id = s.id AND gf.project_id = s.project_id) AS feature_count,
            s.updated_at,
            u.display_name AS facilitator_name
        FROM submissions s
        JOIN users u ON u.id = s.facilitator_id
        LEFT JOIN survey_responses sr ON sr.submission_id = s.id
        LEFT JOIN form_versions fv ON fv.id = sr.form_version_id
        LEFT JOIN forms f ON f.id = fv.form_id
        WHERE s.project_id = $1
          AND s.status <> 'archived'
          AND ($2::boolean OR s.status <> 'draft' OR s.facilitator_id = $3)
        ORDER BY s.updated_at DESC
        LIMIT 6
        "#,
    )
    .bind(project_id)
    .bind(is_admin)
    .bind(user.id)
    .fetch_all(&state.pool)
    .await?;

    for item in &mut recent_submissions {
        item.code = crate::modules::submissions::format_submission_code(item.seq_number);
    }

    Ok(Json(ProjectSummaryResponse {
        project_id,
        submissions_total: counts.submissions_total,
        submissions_finalized: counts.submissions_finalized,
        submissions_draft: counts.submissions_draft,
        surveys_count: counts.surveys_count,
        features_count,
        photos_count,
        published_form,
        recent_submissions,
    }))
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
