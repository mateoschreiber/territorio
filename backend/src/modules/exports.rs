use axum::extract::{Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use chrono::{DateTime, Utc};
use rust_xlsxwriter::{Format, Workbook};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tokio::process::Command;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;
use crate::modules::auth::AdminUser;
use crate::modules::forms::{FormQuestion, FormSchema, QuestionType};
use crate::modules::projects::ensure_project_access;
use crate::modules::submissions::format_submission_code;

#[derive(Deserialize)]
pub struct ExportQuery {
    pub include_drafts: Option<bool>,
    pub dataset: Option<String>,
}

#[derive(FromRow)]
struct ExportSubmissionRow {
    id: Uuid,
    seq_number: i32,
    label: String,
    status: String,
    participation_mode: String,
    facilitator_name: String,
    form_version_id: Option<Uuid>,
    form_title: Option<String>,
    version_number: Option<i32>,
    started: Option<bool>,
    answers: Option<Value>,
    feature_count: i64,
    finalized_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct FormSchemaRow {
    id: Uuid,
    schema_json: Value,
}

#[derive(FromRow)]
struct ExportFeatureRow {
    id: Uuid,
    submission_id: Uuid,
    submission_seq_number: i32,
    submission_label: String,
    submission_status: String,
    category_label: String,
    category_color: String,
    lon: f64,
    lat: f64,
    capture_method: String,
    accuracy_m: Option<f64>,
    comment: String,
    photo_count: i64,
    facilitator_name: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn sanitize_csv_cell(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.is_empty() && trimmed.parse::<f64>().is_ok() {
        return raw.to_string();
    }
    let starts_formula = raw.starts_with(['=', '+', '-', '@', '\t', '\r'])
        || raw.trim_start().starts_with(['=', '+', '-', '@']);
    if starts_formula {
        format!("'{raw}")
    } else {
        raw.to_string()
    }
}

fn escape_csv_field(raw: &str) -> String {
    if raw.contains([',', '"', '\n', '\r']) {
        let escaped = raw.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        raw.to_string()
    }
}

fn csv_text_cell(raw: &str, neutralize_formulas: bool) -> String {
    if neutralize_formulas {
        escape_csv_field(&sanitize_csv_cell(raw))
    } else {
        escape_csv_field(raw)
    }
}

fn csv_raw_cell(raw: &str) -> String {
    escape_csv_field(raw)
}

fn slugify_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        let mapped = match ch {
            'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => Some('a'),
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => Some('e'),
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => Some('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => Some('o'),
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => Some('u'),
            'ñ' | 'Ñ' => Some('n'),
            c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "territorio".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

async fn load_project_slug(pool: &sqlx::PgPool, project_id: Uuid) -> Result<String, AppError> {
    let name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_one(pool)
        .await?;
    Ok(slugify_filename(&name))
}

async fn load_export_submissions(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    include_drafts: bool,
) -> Result<(Vec<ExportSubmissionRow>, HashMap<Uuid, FormSchema>), AppError> {
    let rows = sqlx::query_as::<_, ExportSubmissionRow>(
        r#"
        SELECT
            s.id,
            s.seq_number,
            s.label,
            s.status,
            s.participation_mode,
            u.display_name AS facilitator_name,
            sr.form_version_id,
            f.title AS form_title,
            fv.version_number,
            sr.started,
            sr.answers,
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
          AND (
              ($2 AND s.status <> 'archived')
              OR (NOT $2 AND s.status IN ('finalized', 'reviewed'))
          )
        ORDER BY s.seq_number ASC
        "#,
    )
    .bind(project_id)
    .bind(include_drafts)
    .fetch_all(pool)
    .await?;

    let mut version_ids: Vec<Uuid> = rows.iter().filter_map(|r| r.form_version_id).collect();
    version_ids.sort_unstable();
    version_ids.dedup();

    let mut schemas = HashMap::new();
    if !version_ids.is_empty() {
        let schema_rows = sqlx::query_as::<_, FormSchemaRow>(
            "SELECT id, schema_json FROM form_versions WHERE project_id = $1 AND id = ANY($2)",
        )
        .bind(project_id)
        .bind(&version_ids)
        .fetch_all(pool)
        .await?;

        for sr in schema_rows {
            if let Ok(parsed) = serde_json::from_value::<FormSchema>(sr.schema_json) {
                schemas.insert(sr.id, parsed);
            }
        }
    }

    Ok((rows, schemas))
}

async fn load_export_features(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    include_drafts: bool,
) -> Result<Vec<ExportFeatureRow>, AppError> {
    sqlx::query_as::<_, ExportFeatureRow>(
        r#"
        SELECT
            gf.id,
            gf.submission_id,
            s.seq_number AS submission_seq_number,
            s.label AS submission_label,
            s.status AS submission_status,
            COALESCE(gf.category_snapshot->>'label', mt.label) AS category_label,
            COALESCE(gf.category_snapshot->>'color', mt.color) AS category_color,
            ST_X(gf.geom) AS lon,
            ST_Y(gf.geom) AS lat,
            gf.capture_method,
            gf.accuracy_m,
            gf.comment,
            COALESCE(ff.cnt, 0)::bigint AS photo_count,
            u.display_name AS facilitator_name,
            gf.created_at,
            gf.updated_at
        FROM geo_features gf
        JOIN submissions s ON s.id = gf.submission_id AND s.project_id = gf.project_id
        JOIN marker_types mt ON mt.id = gf.marker_type_id
        JOIN users u ON u.id = s.facilitator_id
        LEFT JOIN (
            SELECT feature_id, COUNT(*) AS cnt
            FROM feature_files
            WHERE project_id = $1
            GROUP BY feature_id
        ) ff ON ff.feature_id = gf.id
        WHERE gf.project_id = $1
          AND (
              ($2 AND s.status <> 'archived')
              OR (NOT $2 AND s.status IN ('finalized', 'reviewed'))
          )
        ORDER BY s.seq_number ASC, gf.created_at ASC
        "#,
    )
    .bind(project_id)
    .bind(include_drafts)
    .fetch_all(pool)
    .await
    .map_err(AppError::from)
}

fn collect_question_columns(
    rows: &[ExportSubmissionRow],
    schemas: &HashMap<Uuid, FormSchema>,
) -> (
    Vec<(String, String)>,
    HashMap<Uuid, HashMap<String, FormQuestion>>,
) {
    let mut columns: Vec<(String, String)> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut q_maps_by_version: HashMap<Uuid, HashMap<String, FormQuestion>> = HashMap::new();

    for row in rows {
        let Some(fv_id) = row.form_version_id else {
            continue;
        };
        if q_maps_by_version.contains_key(&fv_id) {
            continue;
        }
        let Some(schema) = schemas.get(&fv_id) else {
            continue;
        };
        let mut q_map = HashMap::new();
        for sec in &schema.sections {
            for q in &sec.questions {
                if seen_ids.insert(q.id.clone()) {
                    let header = format!("{} [{}]", q.label.trim(), q.id);
                    columns.push((q.id.clone(), header));
                }
                q_map.insert(q.id.clone(), q.clone());
            }
        }
        q_maps_by_version.insert(fv_id, q_map);
    }
    (columns, q_maps_by_version)
}

fn format_answer_cell(q: &FormQuestion, answers: &serde_json::Map<String, Value>) -> String {
    let Some(val) = answers.get(&q.id) else {
        return String::new();
    };
    if val.is_null() {
        return String::new();
    }
    let other_key = format!("{}__other", q.id);
    let other_text = answers
        .get(&other_key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");

    let option_label = |opt_id: &str| -> String {
        if opt_id == "__other__" {
            if other_text.is_empty() {
                "Otros".to_string()
            } else {
                format!("Otros: {other_text}")
            }
        } else {
            q.options
                .iter()
                .find(|o| o.id == opt_id)
                .map(|o| o.label.clone())
                .unwrap_or_else(|| opt_id.to_string())
        }
    };

    match q.question_type {
        QuestionType::Boolean => match val.as_bool() {
            Some(true) => "Sí".to_string(),
            Some(false) => "No".to_string(),
            None => String::new(),
        },
        QuestionType::SingleChoice | QuestionType::Select => {
            val.as_str().map(option_label).unwrap_or_default()
        }
        QuestionType::MultiChoice => val
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(option_label))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default(),
        QuestionType::File => val
            .as_array()
            .map(|arr| format!("{} archivo(s)", arr.len()))
            .unwrap_or_default(),
        QuestionType::Number | QuestionType::Scale => {
            if let Some(n) = val.as_i64() {
                n.to_string()
            } else if let Some(f) = val.as_f64() {
                f.to_string()
            } else {
                String::new()
            }
        }
        QuestionType::ShortText | QuestionType::LongText => {
            val.as_str().unwrap_or_default().to_string()
        }
    }
}

fn build_geojson_value(features: &[ExportFeatureRow]) -> Value {
    let items: Vec<Value> = features
        .iter()
        .map(|f| {
            json!({
                "type": "Feature",
                "id": f.id,
                "geometry": {
                    "type": "Point",
                    "coordinates": [f.lon, f.lat]
                },
                "properties": {
                    "feature_id": f.id,
                    "submission_id": f.submission_id,
                    "submission_code": format_submission_code(f.submission_seq_number),
                    "submission_label": f.submission_label,
                    "submission_status": f.submission_status,
                    "category_label": f.category_label,
                    "category_color": f.category_color,
                    "capture_method": f.capture_method,
                    "accuracy_m": f.accuracy_m,
                    "comment": f.comment,
                    "photo_count": f.photo_count,
                    "facilitator_name": f.facilitator_name,
                    "created_at": f.created_at.to_rfc3339(),
                    "updated_at": f.updated_at.to_rfc3339()
                }
            })
        })
        .collect();

    json!({
        "type": "FeatureCollection",
        "features": items
    })
}

fn build_submissions_csv(
    rows: &[ExportSubmissionRow],
    schemas: &HashMap<Uuid, FormSchema>,
    include_bom: bool,
    neutralize_formulas: bool,
) -> String {
    let (q_cols, q_maps_by_version) = collect_question_columns(rows, schemas);
    let mut out = String::new();
    if include_bom {
        out.push('\u{FEFF}');
    }

    let mut headers: Vec<String> = vec![
        "submission_id",
        "codigo",
        "nombre",
        "estado",
        "modalidad",
        "formulario",
        "version",
        "encuesta_iniciada",
        "puntos_mapa",
        "facilitador",
        "creado_utc",
        "finalizado_utc",
        "actualizado_utc",
    ]
    .into_iter()
    .map(csv_raw_cell)
    .collect();

    for (_, label) in &q_cols {
        headers.push(csv_text_cell(label, neutralize_formulas));
    }
    out.push_str(&headers.join(","));
    out.push_str("\r\n");

    for r in rows {
        let code = format_submission_code(r.seq_number);
        let ans_map = r.answers.as_ref().and_then(|v| v.as_object());
        let q_map = r
            .form_version_id
            .and_then(|fv_id| q_maps_by_version.get(&fv_id));

        let mut cells: Vec<String> = vec![
            csv_raw_cell(&r.id.to_string()),
            csv_raw_cell(&code),
            csv_text_cell(&r.label, neutralize_formulas),
            csv_raw_cell(&r.status),
            csv_raw_cell(&r.participation_mode),
            csv_text_cell(r.form_title.as_deref().unwrap_or(""), neutralize_formulas),
            r.version_number.map(|v| v.to_string()).unwrap_or_default(),
            r.started
                .map(|b| if b { "si" } else { "no" })
                .unwrap_or("no")
                .to_string(),
            r.feature_count.to_string(),
            csv_text_cell(&r.facilitator_name, neutralize_formulas),
            csv_raw_cell(&r.created_at.to_rfc3339()),
            csv_raw_cell(&r.finalized_at.map(|t| t.to_rfc3339()).unwrap_or_default()),
            csv_raw_cell(&r.updated_at.to_rfc3339()),
        ];

        for (q_id, _) in &q_cols {
            let val = match (ans_map, q_map.and_then(|m| m.get(q_id))) {
                (Some(am), Some(q)) => format_answer_cell(q, am),
                _ => String::new(),
            };
            cells.push(csv_text_cell(&val, neutralize_formulas));
        }

        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }

    out
}

fn build_features_csv(rows: &[ExportFeatureRow], include_bom: bool) -> String {
    let mut out = String::new();
    if include_bom {
        out.push('\u{FEFF}');
    }

    let headers = [
        "feature_id",
        "submission_id",
        "codigo_relevamiento",
        "nombre_relevamiento",
        "estado_relevamiento",
        "categoria",
        "color",
        "lon",
        "lat",
        "metodo_captura",
        "precision_m",
        "comentario",
        "cantidad_fotos",
        "facilitador",
        "creado_utc",
        "actualizado_utc",
    ];
    out.push_str(&headers.join(","));
    out.push_str("\r\n");

    for r in rows {
        let code = format_submission_code(r.submission_seq_number);
        let cells = [
            csv_raw_cell(&r.id.to_string()),
            csv_raw_cell(&r.submission_id.to_string()),
            csv_raw_cell(&code),
            csv_text_cell(&r.submission_label, true),
            csv_raw_cell(&r.submission_status),
            csv_text_cell(&r.category_label, true),
            csv_raw_cell(&r.category_color),
            format!("{:.6}", r.lon),
            format!("{:.6}", r.lat),
            csv_raw_cell(&r.capture_method),
            r.accuracy_m.map(|a| format!("{a:.1}")).unwrap_or_default(),
            csv_text_cell(&r.comment, true),
            r.photo_count.to_string(),
            csv_text_cell(&r.facilitator_name, true),
            csv_raw_cell(&r.created_at.to_rfc3339()),
            csv_raw_cell(&r.updated_at.to_rfc3339()),
        ];
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }

    out
}

fn attachment_response(
    content_type: &'static str,
    filename: &str,
    body: Vec<u8>,
) -> Result<Response, AppError> {
    let disp = format!("attachment; filename=\"{filename}\"");
    let mut resp = Response::new(axum::body::Body::from(body));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    resp.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(val) = HeaderValue::from_str(&disp) {
        resp.headers_mut().insert(CONTENT_DISPOSITION, val);
    }
    Ok(resp)
}

pub async fn export_geojson(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;
    let _permit = state
        .export_semaphore
        .acquire()
        .await
        .map_err(|_| AppError::internal("export semaphore closed"))?;

    let include_drafts = query.include_drafts.unwrap_or(false);
    let slug = load_project_slug(&state.pool, project_id).await?;
    let features = load_export_features(&state.pool, project_id, include_drafts).await?;
    let count = features.len();
    let payload =
        serde_json::to_vec_pretty(&build_geojson_value(&features)).map_err(AppError::internal)?;

    record_audit(
        &state.pool,
        Some(admin.id),
        "project.exported",
        "project",
        Some(project_id),
        json!({ "format": "geojson", "include_drafts": include_drafts, "count": count }),
    )
    .await?;

    attachment_response(
        "application/geo+json; charset=utf-8",
        &format!("{slug}_puntos.geojson"),
        payload,
    )
}

pub async fn export_csv(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;
    let _permit = state
        .export_semaphore
        .acquire()
        .await
        .map_err(|_| AppError::internal("export semaphore closed"))?;

    let include_drafts = query.include_drafts.unwrap_or(false);
    let dataset = match query.dataset.as_deref() {
        Some("submissions") => "submissions",
        None | Some("features") => "features",
        Some(_) => {
            return Err(AppError::bad_request(
                "invalid_dataset",
                "dataset debe ser 'features' o 'submissions'.",
            ));
        }
    };
    let slug = load_project_slug(&state.pool, project_id).await?;

    let (csv_text, count, filename) = if dataset == "submissions" {
        let (rows, schemas) =
            load_export_submissions(&state.pool, project_id, include_drafts).await?;
        let count = rows.len();
        (
            build_submissions_csv(&rows, &schemas, true, true),
            count,
            format!("{slug}_encuestas.csv"),
        )
    } else {
        let rows = load_export_features(&state.pool, project_id, include_drafts).await?;
        let count = rows.len();
        (
            build_features_csv(&rows, true),
            count,
            format!("{slug}_puntos.csv"),
        )
    };

    record_audit(
        &state.pool,
        Some(admin.id),
        "project.exported",
        "project",
        Some(project_id),
        json!({ "format": "csv", "dataset": dataset, "include_drafts": include_drafts, "count": count }),
    )
    .await?;

    attachment_response("text/csv; charset=utf-8", &filename, csv_text.into_bytes())
}

pub async fn export_xlsx(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;
    let _permit = state
        .export_semaphore
        .acquire()
        .await
        .map_err(|_| AppError::internal("export semaphore closed"))?;

    let include_drafts = query.include_drafts.unwrap_or(false);
    let slug = load_project_slug(&state.pool, project_id).await?;
    let (submissions, schemas) =
        load_export_submissions(&state.pool, project_id, include_drafts).await?;
    let features = load_export_features(&state.pool, project_id, include_drafts).await?;
    let sub_count = submissions.len();
    let feat_count = features.len();

    let bytes =
        tokio::task::spawn_blocking(move || build_xlsx_bytes(&submissions, &schemas, &features))
            .await
            .map_err(AppError::internal)??;

    record_audit(
        &state.pool,
        Some(admin.id),
        "project.exported",
        "project",
        Some(project_id),
        json!({
            "format": "xlsx",
            "include_drafts": include_drafts,
            "submissions_count": sub_count,
            "features_count": feat_count
        }),
    )
    .await?;

    attachment_response(
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        &format!("{slug}_datos.xlsx"),
        bytes,
    )
}

fn build_xlsx_bytes(
    submissions: &[ExportSubmissionRow],
    schemas: &HashMap<Uuid, FormSchema>,
    features: &[ExportFeatureRow],
) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let header_fmt = Format::new().set_bold();

    // Hoja 1: Relevamientos
    let ws_rel = wb.add_worksheet();
    ws_rel
        .set_name("Relevamientos")
        .map_err(AppError::internal)?;
    let rel_headers = [
        "Código",
        "Nombre",
        "Estado",
        "Modalidad",
        "Formulario",
        "Versión",
        "Puntos en mapa",
        "Facilitador",
        "Creado (UTC)",
        "Finalizado (UTC)",
        "Actualizado (UTC)",
        "ID Relevamiento",
    ];
    for (col, title) in rel_headers.iter().enumerate() {
        ws_rel
            .write_string_with_format(0, col as u16, *title, &header_fmt)
            .map_err(AppError::internal)?;
    }
    for (idx, r) in submissions.iter().enumerate() {
        let row = (idx + 1) as u32;
        ws_rel
            .write_string(row, 0, format_submission_code(r.seq_number))
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(row, 1, sanitize_csv_cell(&r.label))
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(row, 2, &r.status)
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(row, 3, &r.participation_mode)
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(
                row,
                4,
                sanitize_csv_cell(r.form_title.as_deref().unwrap_or("")),
            )
            .map_err(AppError::internal)?;
        if let Some(v) = r.version_number {
            ws_rel
                .write_number(row, 5, v as f64)
                .map_err(AppError::internal)?;
        }
        ws_rel
            .write_number(row, 6, r.feature_count as f64)
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(row, 7, sanitize_csv_cell(&r.facilitator_name))
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(row, 8, r.created_at.to_rfc3339())
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(
                row,
                9,
                r.finalized_at.map(|t| t.to_rfc3339()).unwrap_or_default(),
            )
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(row, 10, r.updated_at.to_rfc3339())
            .map_err(AppError::internal)?;
        ws_rel
            .write_string(row, 11, r.id.to_string())
            .map_err(AppError::internal)?;
    }

    // Hoja 2: Encuestas (respuestas por pregunta)
    let (q_cols, q_maps_by_version) = collect_question_columns(submissions, schemas);
    let ws_enc = wb.add_worksheet();
    ws_enc.set_name("Encuestas").map_err(AppError::internal)?;
    let enc_base_headers = ["Código", "Nombre", "Estado", "Formulario", "Versión"];
    for (col, title) in enc_base_headers.iter().enumerate() {
        ws_enc
            .write_string_with_format(0, col as u16, *title, &header_fmt)
            .map_err(AppError::internal)?;
    }
    for (offset, (_, q_header)) in q_cols.iter().enumerate() {
        ws_enc
            .write_string_with_format(
                0,
                (enc_base_headers.len() + offset) as u16,
                sanitize_csv_cell(q_header),
                &header_fmt,
            )
            .map_err(AppError::internal)?;
    }
    for (idx, r) in submissions.iter().enumerate() {
        let row = (idx + 1) as u32;
        let ans_map = r.answers.as_ref().and_then(|v| v.as_object());
        let q_map = r
            .form_version_id
            .and_then(|fv_id| q_maps_by_version.get(&fv_id));

        ws_enc
            .write_string(row, 0, format_submission_code(r.seq_number))
            .map_err(AppError::internal)?;
        ws_enc
            .write_string(row, 1, sanitize_csv_cell(&r.label))
            .map_err(AppError::internal)?;
        ws_enc
            .write_string(row, 2, &r.status)
            .map_err(AppError::internal)?;
        ws_enc
            .write_string(
                row,
                3,
                sanitize_csv_cell(r.form_title.as_deref().unwrap_or("")),
            )
            .map_err(AppError::internal)?;
        if let Some(v) = r.version_number {
            ws_enc
                .write_number(row, 4, v as f64)
                .map_err(AppError::internal)?;
        }

        for (offset, (q_id, _)) in q_cols.iter().enumerate() {
            let col = (enc_base_headers.len() + offset) as u16;
            match (ans_map, q_map.and_then(|m| m.get(q_id))) {
                (Some(am), Some(q)) => {
                    if matches!(q.question_type, QuestionType::Number | QuestionType::Scale) {
                        if let Some(num) = am
                            .get(q_id)
                            .and_then(|v| v.as_f64())
                            .filter(|n| n.is_finite())
                        {
                            ws_enc
                                .write_number(row, col, num)
                                .map_err(AppError::internal)?;
                            continue;
                        }
                    }
                    let val = format_answer_cell(q, am);
                    ws_enc
                        .write_string(row, col, sanitize_csv_cell(&val))
                        .map_err(AppError::internal)?;
                }
                _ => {
                    ws_enc
                        .write_string(row, col, "")
                        .map_err(AppError::internal)?;
                }
            }
        }
    }

    // Hoja 3: Puntos de mapa
    let ws_pts = wb.add_worksheet();
    ws_pts.set_name("Puntos_Mapa").map_err(AppError::internal)?;
    let pts_headers = [
        "ID Punto",
        "Código Relevamiento",
        "Nombre Relevamiento",
        "Estado",
        "Categoría",
        "Color",
        "Longitud",
        "Latitud",
        "Método captura",
        "Precisión (m)",
        "Comentario",
        "Fotos",
        "Facilitador",
        "Creado (UTC)",
        "Actualizado (UTC)",
        "ID Relevamiento",
    ];
    for (col, title) in pts_headers.iter().enumerate() {
        ws_pts
            .write_string_with_format(0, col as u16, *title, &header_fmt)
            .map_err(AppError::internal)?;
    }
    for (idx, f) in features.iter().enumerate() {
        let row = (idx + 1) as u32;
        ws_pts
            .write_string(row, 0, f.id.to_string())
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 1, format_submission_code(f.submission_seq_number))
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 2, sanitize_csv_cell(&f.submission_label))
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 3, &f.submission_status)
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 4, sanitize_csv_cell(&f.category_label))
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 5, &f.category_color)
            .map_err(AppError::internal)?;
        ws_pts
            .write_number(row, 6, f.lon)
            .map_err(AppError::internal)?;
        ws_pts
            .write_number(row, 7, f.lat)
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 8, &f.capture_method)
            .map_err(AppError::internal)?;
        if let Some(acc) = f.accuracy_m {
            ws_pts
                .write_number(row, 9, acc)
                .map_err(AppError::internal)?;
        }
        ws_pts
            .write_string(row, 10, sanitize_csv_cell(&f.comment))
            .map_err(AppError::internal)?;
        ws_pts
            .write_number(row, 11, f.photo_count as f64)
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 12, sanitize_csv_cell(&f.facilitator_name))
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 13, f.created_at.to_rfc3339())
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 14, f.updated_at.to_rfc3339())
            .map_err(AppError::internal)?;
        ws_pts
            .write_string(row, 15, f.submission_id.to_string())
            .map_err(AppError::internal)?;
    }

    wb.save_to_buffer().map_err(AppError::internal)
}

pub async fn export_gpkg(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;
    let _permit = state
        .export_semaphore
        .acquire()
        .await
        .map_err(|_| AppError::internal("export semaphore closed"))?;

    let include_drafts = query.include_drafts.unwrap_or(false);
    let slug = load_project_slug(&state.pool, project_id).await?;
    let (submissions, schemas) =
        load_export_submissions(&state.pool, project_id, include_drafts).await?;
    let features = load_export_features(&state.pool, project_id, include_drafts).await?;

    let work_dir = std::env::temp_dir().join(format!("territorio_gpkg_{}", Uuid::new_v4()));
    tokio::fs::create_dir_all(&work_dir)
        .await
        .map_err(AppError::internal)?;
    let _guard = TempDirGuard(work_dir.clone());

    let geojson_path = work_dir.join("puntos_mapa.geojson");
    let csv_path = work_dir.join("relevamientos.csv");
    let gpkg_path = work_dir.join("export.gpkg");

    let geojson_bytes =
        serde_json::to_vec(&build_geojson_value(&features)).map_err(AppError::internal)?;
    tokio::fs::write(&geojson_path, geojson_bytes)
        .await
        .map_err(AppError::internal)?;

    let csv_text = build_submissions_csv(&submissions, &schemas, false, false);
    tokio::fs::write(&csv_path, csv_text.as_bytes())
        .await
        .map_err(AppError::internal)?;

    let out1 = Command::new("ogr2ogr")
        .arg("-f")
        .arg("GPKG")
        .arg(&gpkg_path)
        .arg(&geojson_path)
        .arg("-nln")
        .arg("puntos_mapa")
        .arg("-nlt")
        .arg("POINT")
        .arg("-a_srs")
        .arg("EPSG:4326")
        .output()
        .await
        .map_err(|e| AppError::internal(format!("ogr2ogr puntos error: {e}")))?;

    if !out1.status.success() {
        let stderr = String::from_utf8_lossy(&out1.stderr);
        return Err(AppError::internal(format!(
            "ogr2ogr puntos_mapa falló: {stderr}"
        )));
    }

    let out2 = Command::new("ogr2ogr")
        .arg("-f")
        .arg("GPKG")
        .arg("-update")
        .arg("-append")
        .arg(&gpkg_path)
        .arg(&csv_path)
        .arg("-nln")
        .arg("relevamientos")
        .output()
        .await
        .map_err(|e| AppError::internal(format!("ogr2ogr relevamientos error: {e}")))?;

    if !out2.status.success() {
        let stderr = String::from_utf8_lossy(&out2.stderr);
        return Err(AppError::internal(format!(
            "ogr2ogr relevamientos falló: {stderr}"
        )));
    }

    let gpkg_bytes = tokio::fs::read(&gpkg_path)
        .await
        .map_err(AppError::internal)?;

    record_audit(
        &state.pool,
        Some(admin.id),
        "project.exported",
        "project",
        Some(project_id),
        json!({
            "format": "gpkg",
            "include_drafts": include_drafts,
            "submissions_count": submissions.len(),
            "features_count": features.len()
        }),
    )
    .await?;

    attachment_response(
        "application/geopackage+sqlite3",
        &format!("{slug}.gpkg"),
        gpkg_bytes,
    )
}
