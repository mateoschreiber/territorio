use axum::Json;
use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::FromRow;
use std::collections::BTreeSet;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;
use crate::modules::auth::{AdminUser, AuthUser};
use crate::modules::forms::{FormSchema, has_any_meaningful_answer, validate_answers};
use crate::modules::projects::ensure_project_access;

#[derive(Serialize, FromRow)]
pub struct SubmissionListItemDto {
    pub id: Uuid,
    pub project_id: Uuid,
    pub facilitator_id: Uuid,
    pub facilitator_name: String,
    pub participation_mode: String,
    pub status: String,
    pub revision: i32,
    pub form_version_id: Option<Uuid>,
    pub form_title: Option<String>,
    pub version_number: Option<i32>,
    pub started: Option<bool>,
    pub feature_count: i64,
    pub finalized_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct SubmissionsListResponse {
    pub submissions: Vec<SubmissionListItemDto>,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Serialize)]
pub struct SubmissionHeaderDto {
    pub id: Uuid,
    pub project_id: Uuid,
    pub facilitator_id: Uuid,
    pub facilitator_name: String,
    pub participation_mode: String,
    pub status: String,
    pub revision: i32,
    pub finalized_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct PinnedFormVersionDto {
    pub id: Uuid,
    pub form_id: Uuid,
    pub form_title: String,
    pub version_number: i32,
    pub schema_json: Value,
    pub ui_json: Value,
}

#[derive(Serialize)]
pub struct SurveyResponseDto {
    pub id: Uuid,
    pub form_version_id: Uuid,
    pub started: bool,
    pub answers: Value,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct SubmissionDetailResponse {
    pub submission: SubmissionHeaderDto,
    pub survey_response: Option<SurveyResponseDto>,
    pub form_version: Option<PinnedFormVersionDto>,
    pub feature_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voluntary_data: Option<Value>,
}

#[derive(Deserialize)]
pub struct SubmissionListQuery {
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Deserialize)]
pub struct UpsertSubmissionRequest {
    pub form_version_id: Uuid,
    pub participation_mode: String,
    #[serde(default = "default_true")]
    pub started: bool,
    pub answers: Value,
    pub voluntary_data: Option<Value>,
    pub expected_revision: Option<i32>,
}

#[derive(Deserialize)]
pub struct FinalizeSubmissionRequest {
    pub expected_revision: i32,
}

#[derive(Deserialize)]
pub struct AdminEditSubmissionRequest {
    pub answers: Value,
    pub reason: String,
    pub status: Option<String>,
    pub expected_revision: Option<i32>,
}

fn default_true() -> bool {
    true
}

fn validate_participation_mode(mode: &str) -> Result<&'static str, AppError> {
    match mode.trim() {
        "anonymous" => Ok("anonymous"),
        "voluntary" => Ok("voluntary"),
        _ => Err(AppError::unprocessable(
            "invalid_participation_mode",
            "La modalidad debe ser 'anonymous' o 'voluntary'.",
        )),
    }
}

fn validate_submission_status_filter(status: &str) -> Result<&'static str, AppError> {
    match status.trim() {
        "draft" => Ok("draft"),
        "finalized" => Ok("finalized"),
        "reviewed" => Ok("reviewed"),
        "archived" => Ok("archived"),
        _ => Err(AppError::unprocessable(
            "invalid_status",
            "Estado de relevamiento inválido.",
        )),
    }
}

fn normalize_voluntary_data(
    mode: &str,
    voluntary: Option<Value>,
) -> Result<Option<Value>, AppError> {
    if mode == "anonymous" {
        return Ok(None);
    }
    let Some(val) = voluntary else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(None);
    }
    let Some(obj) = val.as_object() else {
        return Err(AppError::unprocessable(
            "invalid_voluntary_data",
            "Los datos voluntarios deben ser un objeto JSON.",
        ));
    };

    let mut clean = Map::new();
    for key in ["nombre_o_alias", "contacto", "referencia_barrial"] {
        if let Some(raw) = obj.get(key) {
            if raw.is_null() {
                continue;
            }
            let Some(s) = raw.as_str() else {
                return Err(AppError::unprocessable(
                    "invalid_voluntary_data",
                    format!("El campo voluntario '{key}' debe ser texto."),
                ));
            };
            let trimmed = s.trim();
            if trimmed.chars().count() > 200 {
                return Err(AppError::unprocessable(
                    "invalid_voluntary_data",
                    format!("El campo voluntario '{key}' supera los 200 caracteres."),
                ));
            }
            if !trimmed.is_empty() {
                clean.insert(key.to_string(), Value::String(trimmed.to_string()));
            }
        }
    }

    if clean.is_empty() {
        Ok(None)
    } else {
        Ok(Some(Value::Object(clean)))
    }
}

pub async fn list_submissions(
    user: AuthUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<SubmissionListQuery>,
) -> Result<Json<SubmissionsListResponse>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;

    let status_filter = match &query.status {
        Some(s) if !s.trim().is_empty() => Some(validate_submission_status_filter(s)?),
        _ => None,
    };
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);

    let submissions = sqlx::query_as::<_, SubmissionListItemDto>(
        r#"
        SELECT
            s.id,
            s.project_id,
            s.facilitator_id,
            u.display_name AS facilitator_name,
            s.participation_mode,
            s.status,
            s.revision,
            sr.form_version_id,
            f.title AS form_title,
            fv.version_number,
            sr.started,
            COALESCE(fc.cnt, 0)::bigint AS feature_count,
            s.finalized_at,
            s.created_at,
            s.updated_at
        FROM submissions s
        JOIN users u ON u.id = s.facilitator_id
        LEFT JOIN survey_responses sr ON sr.submission_id = s.id
        LEFT JOIN form_versions fv ON fv.id = sr.form_version_id
        LEFT JOIN forms f ON f.id = fv.form_id
        LEFT JOIN (
            SELECT submission_id, COUNT(*) AS cnt
            FROM geo_features
            WHERE project_id = $1
            GROUP BY submission_id
        ) fc ON fc.submission_id = s.id
        WHERE s.project_id = $1
          AND ($2::text IS NULL OR s.status = $2)
          AND ($3 OR s.facilitator_id = $4 OR s.status IN ('finalized', 'reviewed'))
        ORDER BY s.updated_at DESC
        LIMIT $5 OFFSET $6
        "#,
    )
    .bind(project_id)
    .bind(status_filter)
    .bind(user.is_admin())
    .bind(user.id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(SubmissionsListResponse {
        submissions,
        limit,
        offset,
    }))
}

pub async fn get_submission(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, submission_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<SubmissionDetailResponse>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;
    fetch_submission_detail(&state.pool, &user, project_id, submission_id)
        .await
        .map(Json)
}

pub async fn upsert_submission(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, submission_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpsertSubmissionRequest>,
) -> Result<Json<SubmissionDetailResponse>, AppError> {
    let project = ensure_project_access(&state.pool, &user, project_id).await?;
    let mode = validate_participation_mode(&payload.participation_mode)?;
    let allow_anonymous = project
        .config
        .get("allow_anonymous")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if mode == "anonymous" && !allow_anonymous {
        return Err(AppError::unprocessable(
            "anonymous_disabled",
            "Este proyecto requiere datos voluntarios de participación.",
        ));
    }

    let clean_voluntary = normalize_voluntary_data(mode, payload.voluntary_data)?;

    let fv_row: Option<(String, Value)> = sqlx::query_as(
        "SELECT status, schema_json FROM form_versions WHERE id = $1 AND project_id = $2",
    )
    .bind(payload.form_version_id)
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?;

    let Some((fv_status, fv_schema_json)) = fv_row else {
        return Err(AppError::not_found(
            "La versión de formulario indicada no existe en este proyecto.",
        ));
    };
    if fv_status != "published" {
        return Err(AppError::unprocessable(
            "form_version_not_published",
            "Solo se pueden registrar relevamientos sobre una versión publicada.",
        ));
    }

    let schema: FormSchema = serde_json::from_value(fv_schema_json).map_err(AppError::internal)?;
    if let Err(fields) = validate_answers(&schema, &payload.answers, false) {
        return Err(AppError::unprocessable(
            "validation_failed",
            "Hay respuestas con formato inválido.",
        )
        .with_details(json!({ "fields": fields })));
    }

    let mut tx = state.pool.begin().await?;
    let existing: Option<(Uuid, String, i32)> = sqlx::query_as(
        "SELECT facilitator_id, status, revision FROM submissions WHERE id = $1 AND project_id = $2 FOR UPDATE",
    )
    .bind(submission_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    match existing {
        None => {
            if project.status == "archived" {
                return Err(AppError::conflict(
                    "project_archived",
                    "El proyecto está archivado; no admite nuevos relevamientos.",
                ));
            }
            if project.status == "draft" && !user.is_admin() {
                return Err(AppError::conflict(
                    "project_not_active",
                    "El proyecto aún está en borrador y no admite relevamientos de campo.",
                ));
            }

            sqlx::query(
                r#"
                INSERT INTO submissions (id, project_id, facilitator_id, participation_mode, status, revision)
                VALUES ($1, $2, $3, $4, 'draft', 1)
                "#,
            )
            .bind(submission_id)
            .bind(project_id)
            .bind(user.id)
            .bind(mode)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                INSERT INTO survey_responses (submission_id, project_id, form_version_id, started, answers)
                VALUES ($1, $2, $3, $4, $5)
                "#,
            )
            .bind(submission_id)
            .bind(project_id)
            .bind(payload.form_version_id)
            .bind(payload.started)
            .bind(&payload.answers)
            .execute(&mut *tx)
            .await?;

            if let Some(vdata) = clean_voluntary {
                sqlx::query(
                    "INSERT INTO respondent_data (submission_id, voluntary_data) VALUES ($1, $2)",
                )
                .bind(submission_id)
                .bind(vdata)
                .execute(&mut *tx)
                .await?;
            }
        }
        Some((owner_id, status, current_revision)) => {
            if !user.is_admin() && owner_id != user.id {
                return Err(AppError::forbidden(
                    "Solo puedes editar tus propios borradores.",
                ));
            }
            if status != "draft" {
                return Err(AppError::conflict(
                    "submission_locked",
                    "Este relevamiento ya fue finalizado y es de solo lectura.",
                ));
            }
            if payload.expected_revision != Some(current_revision) {
                return Err(AppError::conflict(
                    "revision_conflict",
                    "El borrador cambió en otro dispositivo. Revisa la versión vigente antes de guardar.",
                )
                .with_details(json!({ "current_revision": current_revision })));
            }

            let pinned_version: Option<Uuid> = sqlx::query_scalar(
                "SELECT form_version_id FROM survey_responses WHERE submission_id = $1",
            )
            .bind(submission_id)
            .fetch_optional(&mut *tx)
            .await?;

            match pinned_version {
                Some(pv) if pv != payload.form_version_id => {
                    return Err(AppError::conflict(
                        "form_version_pinned",
                        "No se puede cambiar la versión de encuesta de un relevamiento iniciado.",
                    ));
                }
                Some(_) => {
                    sqlx::query(
                        r#"
                        UPDATE survey_responses
                        SET started = $2, answers = $3, updated_at = now()
                        WHERE submission_id = $1
                        "#,
                    )
                    .bind(submission_id)
                    .bind(payload.started)
                    .bind(&payload.answers)
                    .execute(&mut *tx)
                    .await?;
                }
                None => {
                    sqlx::query(
                        r#"
                        INSERT INTO survey_responses (submission_id, project_id, form_version_id, started, answers)
                        VALUES ($1, $2, $3, $4, $5)
                        "#,
                    )
                    .bind(submission_id)
                    .bind(project_id)
                    .bind(payload.form_version_id)
                    .bind(payload.started)
                    .bind(&payload.answers)
                    .execute(&mut *tx)
                    .await?;
                }
            }

            sqlx::query(
                r#"
                UPDATE submissions
                SET participation_mode = $2, revision = revision + 1, updated_at = now()
                WHERE id = $1
                "#,
            )
            .bind(submission_id)
            .bind(mode)
            .execute(&mut *tx)
            .await?;

            if let Some(vdata) = clean_voluntary {
                sqlx::query(
                    r#"
                    INSERT INTO respondent_data (submission_id, voluntary_data, updated_at)
                    VALUES ($1, $2, now())
                    ON CONFLICT (submission_id)
                    DO UPDATE SET voluntary_data = EXCLUDED.voluntary_data, updated_at = now()
                    "#,
                )
                .bind(submission_id)
                .bind(vdata)
                .execute(&mut *tx)
                .await?;
            } else {
                sqlx::query("DELETE FROM respondent_data WHERE submission_id = $1")
                    .bind(submission_id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }

    tx.commit().await?;
    let detail = fetch_submission_detail(&state.pool, &user, project_id, submission_id).await?;
    Ok(Json(detail))
}

pub async fn finalize_submission(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, submission_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<FinalizeSubmissionRequest>,
) -> Result<Json<SubmissionDetailResponse>, AppError> {
    let project = ensure_project_access(&state.pool, &user, project_id).await?;
    let project_mode = project
        .config
        .get("participation_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("both");

    let mut tx = state.pool.begin().await?;
    let sub: Option<(Uuid, String, i32)> = sqlx::query_as(
        "SELECT facilitator_id, status, revision FROM submissions WHERE id = $1 AND project_id = $2 FOR UPDATE",
    )
    .bind(submission_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((owner_id, status, current_revision)) = sub else {
        return Err(AppError::not_found("Relevamiento no encontrado."));
    };
    if !user.is_admin() && owner_id != user.id {
        return Err(AppError::forbidden(
            "Solo puedes finalizar tus propios relevamientos.",
        ));
    }
    if status != "draft" {
        return Err(AppError::conflict(
            "already_finalized",
            "El relevamiento ya fue finalizado.",
        ));
    }
    if payload.expected_revision != current_revision {
        return Err(AppError::conflict(
            "revision_conflict",
            "La revisión local no coincide con el servidor.",
        )
        .with_details(json!({ "current_revision": current_revision })));
    }

    let feature_checks: Vec<(String, String, bool, bool, i64)> = sqlx::query_as(
        r#"
        SELECT
            gf.comment,
            mt.label,
            mt.require_comment,
            mt.require_photo,
            COUNT(ff.file_id)::bigint AS photo_count
        FROM geo_features gf
        JOIN marker_types mt ON mt.id = gf.marker_type_id
        LEFT JOIN feature_files ff ON ff.feature_id = gf.id
        WHERE gf.submission_id = $1 AND gf.project_id = $2
        GROUP BY gf.id, mt.label, mt.require_comment, mt.require_photo
        "#,
    )
    .bind(submission_id)
    .bind(project_id)
    .fetch_all(&mut *tx)
    .await?;

    let feature_count = feature_checks.len();
    for (comment, cat_label, req_comment, req_photo, photo_count) in &feature_checks {
        if *req_comment && comment.trim().is_empty() {
            return Err(AppError::unprocessable(
                "feature_comment_required",
                format!("Un marcador de categoría «{cat_label}» requiere comentario obligatorio."),
            ));
        }
        if *req_photo && *photo_count == 0 {
            return Err(AppError::unprocessable(
                "feature_photo_required",
                format!("Un marcador de categoría «{cat_label}» requiere al menos una fotografía."),
            ));
        }
    }

    if project_mode == "survey_only" && feature_count > 0 {
        return Err(AppError::unprocessable(
            "map_disabled_for_project",
            "El proyecto es solo encuesta; no admite marcadores en mapa.",
        ));
    }
    if project_mode == "map_only" && feature_count == 0 {
        return Err(AppError::unprocessable(
            "feature_required",
            "Este proyecto es solo mapa; agrega al menos un punto antes de finalizar.",
        ));
    }

    let survey_row: Option<(bool, Value, Value)> = sqlx::query_as(
        r#"
        SELECT sr.started, sr.answers, fv.schema_json
        FROM survey_responses sr
        JOIN form_versions fv ON fv.id = sr.form_version_id
        WHERE sr.submission_id = $1
        "#,
    )
    .bind(submission_id)
    .fetch_optional(&mut *tx)
    .await?;

    let mut survey_valid = false;
    if let Some((started, answers, schema_json)) = survey_row {
        if started {
            let schema: FormSchema =
                serde_json::from_value(schema_json).map_err(AppError::internal)?;
            let has_ans = has_any_meaningful_answer(&schema, &answers);
            if !has_ans && feature_count == 0 {
                return Err(AppError::unprocessable(
                    "empty_submission",
                    "Debes completar la encuesta o registrar al menos un punto antes de finalizar.",
                ));
            }
            if has_ans {
                if let Err(fields) = validate_answers(&schema, &answers, true) {
                    return Err(AppError::unprocessable(
                        "validation_failed",
                        "Faltan preguntas obligatorias o hay respuestas inválidas.",
                    )
                    .with_details(json!({ "fields": fields })));
                }
                survey_valid = true;
            }
        }
    }

    if !survey_valid && feature_count == 0 {
        return Err(AppError::unprocessable(
            "empty_submission",
            "Debes responder la encuesta o registrar al menos un marcador antes de finalizar.",
        ));
    }

    sqlx::query(
        r#"
        UPDATE submissions
        SET status = 'finalized', finalized_at = COALESCE(finalized_at, now()), revision = revision + 1, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(submission_id)
    .execute(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(user.id),
        "submission.finalized",
        "submission",
        Some(submission_id),
        json!({ "project_id": project_id, "feature_count": feature_count, "survey_valid": survey_valid }),
    )
    .await?;

    tx.commit().await?;
    let detail = fetch_submission_detail(&state.pool, &user, project_id, submission_id).await?;
    Ok(Json(detail))
}

pub async fn admin_edit_submission(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, submission_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<AdminEditSubmissionRequest>,
) -> Result<Json<SubmissionDetailResponse>, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let reason = payload.reason.trim();
    if reason.chars().count() < 5 || reason.chars().count() > 500 {
        return Err(AppError::unprocessable(
            "reason_required",
            "Debes indicar un motivo de corrección de entre 5 y 500 caracteres.",
        ));
    }

    let next_status = match payload.status.as_deref() {
        None => "reviewed",
        Some("finalized") => "finalized",
        Some("reviewed") => "reviewed",
        Some("archived") => "archived",
        Some(_) => {
            return Err(AppError::unprocessable(
                "invalid_status",
                "La edición administrativa solo admite 'finalized', 'reviewed' o 'archived'.",
            ));
        }
    };

    let mut tx = state.pool.begin().await?;
    let sub: Option<(String, i32)> = sqlx::query_as(
        "SELECT status, revision FROM submissions WHERE id = $1 AND project_id = $2 FOR UPDATE",
    )
    .bind(submission_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((current_status, current_revision)) = sub else {
        return Err(AppError::not_found("Relevamiento no encontrado."));
    };
    if current_status == "draft" {
        return Err(AppError::conflict(
            "submission_is_draft",
            "El relevamiento sigue en borrador; aún no fue finalizado.",
        ));
    }
    if let Some(exp) = payload.expected_revision {
        if exp != current_revision {
            return Err(AppError::conflict(
                "revision_conflict",
                "El registro fue modificado por otro administrador.",
            )
            .with_details(json!({ "current_revision": current_revision })));
        }
    }

    let (old_answers, schema_json): (Value, Value) = sqlx::query_as(
        r#"
        SELECT sr.answers, fv.schema_json
        FROM survey_responses sr
        JOIN form_versions fv ON fv.id = sr.form_version_id
        WHERE sr.submission_id = $1
        "#,
    )
    .bind(submission_id)
    .fetch_one(&mut *tx)
    .await?;

    let schema: FormSchema = serde_json::from_value(schema_json).map_err(AppError::internal)?;
    if let Err(fields) = validate_answers(&schema, &payload.answers, true) {
        return Err(AppError::unprocessable(
            "validation_failed",
            "Las respuestas corregidas no cumplen con la versión fijada del formulario.",
        )
        .with_details(json!({ "fields": fields })));
    }

    let changed_fields = diff_answer_keys(&old_answers, &payload.answers);

    sqlx::query(
        "UPDATE survey_responses SET answers = $2, updated_at = now() WHERE submission_id = $1",
    )
    .bind(submission_id)
    .bind(&payload.answers)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE submissions SET status = $2, revision = revision + 1, updated_at = now() WHERE id = $1",
    )
    .bind(submission_id)
    .bind(next_status)
    .execute(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "submission.admin_edited",
        "submission",
        Some(submission_id),
        json!({
            "project_id": project_id,
            "reason": reason,
            "previous_status": current_status,
            "new_status": next_status,
            "changed_fields": changed_fields
        }),
    )
    .await?;

    tx.commit().await?;
    let detail = fetch_submission_detail(&state.pool, &admin, project_id, submission_id).await?;
    Ok(Json(detail))
}

fn diff_answer_keys(old_val: &Value, new_val: &Value) -> Vec<String> {
    let old_map = old_val.as_object();
    let new_map = new_val.as_object();
    let mut keys = BTreeSet::new();
    if let Some(m) = old_map {
        keys.extend(m.keys().cloned());
    }
    if let Some(m) = new_map {
        keys.extend(m.keys().cloned());
    }
    keys.into_iter()
        .filter(|k| old_map.and_then(|m| m.get(k)) != new_map.and_then(|m| m.get(k)))
        .collect()
}

#[derive(FromRow)]
struct DetailRow {
    id: Uuid,
    project_id: Uuid,
    facilitator_id: Uuid,
    facilitator_name: String,
    participation_mode: String,
    status: String,
    revision: i32,
    finalized_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    sr_id: Option<Uuid>,
    form_version_id: Option<Uuid>,
    started: Option<bool>,
    answers: Option<Value>,
    sr_updated_at: Option<DateTime<Utc>>,
    form_id: Option<Uuid>,
    form_title: Option<String>,
    version_number: Option<i32>,
    schema_json: Option<Value>,
    ui_json: Option<Value>,
    feature_count: i64,
    voluntary_data: Option<Value>,
}

async fn fetch_submission_detail(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    project_id: Uuid,
    submission_id: Uuid,
) -> Result<SubmissionDetailResponse, AppError> {
    let row = sqlx::query_as::<_, DetailRow>(
        r#"
        SELECT
            s.id,
            s.project_id,
            s.facilitator_id,
            u.display_name AS facilitator_name,
            s.participation_mode,
            s.status,
            s.revision,
            s.finalized_at,
            s.created_at,
            s.updated_at,
            sr.id AS sr_id,
            sr.form_version_id,
            sr.started,
            sr.answers,
            sr.updated_at AS sr_updated_at,
            fv.form_id,
            f.title AS form_title,
            fv.version_number,
            fv.schema_json,
            fv.ui_json,
            (SELECT COUNT(*)::bigint FROM geo_features gf WHERE gf.submission_id = s.id) AS feature_count,
            rd.voluntary_data
        FROM submissions s
        JOIN users u ON u.id = s.facilitator_id
        LEFT JOIN survey_responses sr ON sr.submission_id = s.id
        LEFT JOIN form_versions fv ON fv.id = sr.form_version_id
        LEFT JOIN forms f ON f.id = fv.form_id
        LEFT JOIN respondent_data rd ON rd.submission_id = s.id
        WHERE s.id = $1 AND s.project_id = $2
        "#,
    )
    .bind(submission_id)
    .bind(project_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("Relevamiento no encontrado."))?;

    if !user.is_admin()
        && row.facilitator_id != user.id
        && !matches!(row.status.as_str(), "finalized" | "reviewed")
    {
        return Err(AppError::forbidden(
            "No tienes permiso para ver borradores de otro facilitador.",
        ));
    }

    let can_see_voluntary =
        user.is_admin() || (row.facilitator_id == user.id && row.status == "draft");

    let survey_response = match (
        row.sr_id,
        row.form_version_id,
        row.started,
        row.answers,
        row.sr_updated_at,
    ) {
        (Some(sr_id), Some(fv_id), Some(started), Some(answers), Some(sr_updated_at)) => {
            Some(SurveyResponseDto {
                id: sr_id,
                form_version_id: fv_id,
                started,
                answers,
                updated_at: sr_updated_at,
            })
        }
        _ => None,
    };

    let form_version = match (
        row.form_version_id,
        row.form_id,
        row.form_title,
        row.version_number,
        row.schema_json,
        row.ui_json,
    ) {
        (
            Some(id),
            Some(form_id),
            Some(form_title),
            Some(version_number),
            Some(schema_json),
            Some(ui_json),
        ) => Some(PinnedFormVersionDto {
            id,
            form_id,
            form_title,
            version_number,
            schema_json,
            ui_json,
        }),
        _ => None,
    };

    Ok(SubmissionDetailResponse {
        submission: SubmissionHeaderDto {
            id: row.id,
            project_id: row.project_id,
            facilitator_id: row.facilitator_id,
            facilitator_name: row.facilitator_name,
            participation_mode: row.participation_mode,
            status: row.status,
            revision: row.revision,
            finalized_at: row.finalized_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        },
        survey_response,
        form_version,
        feature_count: row.feature_count,
        voluntary_data: if can_see_voluntary {
            row.voluntary_data
        } else {
            None
        },
    })
}
