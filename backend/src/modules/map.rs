use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;
use std::collections::HashMap;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;
use crate::modules::auth::{AdminUser, AuthUser};
use crate::modules::files::{FileSummaryDto, remove_stored_files};
use crate::modules::projects::ensure_project_access;

#[derive(Serialize, FromRow)]
pub struct MarkerTypeDto {
    pub id: Uuid,
    pub project_id: Uuid,
    pub slug: String,
    pub label: String,
    pub icon: String,
    pub color: String,
    pub sort_order: i32,
    pub active: bool,
    pub require_photo: bool,
    pub require_comment: bool,
    pub max_photos: i32,
    pub feature_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct MarkerTypesListResponse {
    pub marker_types: Vec<MarkerTypeDto>,
}

#[derive(Deserialize)]
pub struct CreateMarkerTypeRequest {
    #[serde(default)]
    pub seed_default: bool,
    pub slug: Option<String>,
    pub label: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub sort_order: Option<i32>,
    pub require_photo: Option<bool>,
    pub require_comment: Option<bool>,
    pub max_photos: Option<i32>,
}

#[derive(Deserialize)]
pub struct UpdateMarkerTypeRequest {
    pub label: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub sort_order: Option<i32>,
    pub active: Option<bool>,
    pub require_photo: Option<bool>,
    pub require_comment: Option<bool>,
    pub max_photos: Option<i32>,
}

#[derive(Serialize)]
pub struct DeleteMarkerTypeResponse {
    pub action: &'static str,
    pub message: String,
    pub id: Uuid,
}

#[derive(Serialize)]
pub struct GeoFeaturePropertiesDto {
    pub id: Uuid,
    pub project_id: Uuid,
    pub submission_id: Uuid,
    pub submission_status: String,
    pub marker_type_id: Uuid,
    pub category_snapshot: Value,
    pub capture_method: String,
    pub accuracy_m: Option<f64>,
    pub original_fix: Option<[f64; 2]>,
    pub comment: String,
    pub revision: i32,
    pub facilitator_id: Uuid,
    pub facilitator_name: String,
    pub photos: Vec<FileSummaryDto>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct GeoJsonPointGeometry {
    #[serde(rename = "type")]
    pub geom_type: &'static str,
    pub coordinates: [f64; 2],
}

#[derive(Serialize)]
pub struct GeoFeatureDto {
    #[serde(rename = "type")]
    pub feature_type: &'static str,
    pub id: Uuid,
    pub geometry: GeoJsonPointGeometry,
    pub properties: GeoFeaturePropertiesDto,
}

#[derive(Serialize)]
pub struct FeatureCollectionResponse {
    #[serde(rename = "type")]
    pub collection_type: &'static str,
    pub truncated: bool,
    pub features: Vec<GeoFeatureDto>,
}

#[derive(Deserialize)]
pub struct FeaturesQuery {
    pub bbox: Option<String>,
    pub category: Option<Uuid>,
    pub submission_id: Option<Uuid>,
    pub status: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Deserialize)]
pub struct UpsertFeatureRequest {
    pub submission_id: Option<Uuid>,
    pub marker_type_id: Uuid,
    pub lon: f64,
    pub lat: f64,
    pub capture_method: String,
    pub accuracy_m: Option<f64>,
    pub original_fix: Option<[f64; 2]>,
    #[serde(default)]
    pub comment: String,
    pub expected_revision: Option<i32>,
}

#[derive(Deserialize)]
pub struct AdminEditFeatureRequest {
    pub marker_type_id: Option<Uuid>,
    pub lon: Option<f64>,
    pub lat: Option<f64>,
    pub comment: Option<String>,
    pub reason: String,
    pub expected_revision: Option<i32>,
}

pub fn validate_wgs84(lon: f64, lat: f64) -> Result<(), AppError> {
    if !lon.is_finite()
        || !lat.is_finite()
        || !(-180.0..=180.0).contains(&lon)
        || !(-90.0..=90.0).contains(&lat)
    {
        return Err(AppError::unprocessable(
            "invalid_coordinates",
            "Coordenadas WGS84 inválidas (longitud -180..180, latitud -90..90).",
        ));
    }
    Ok(())
}

pub fn validate_capture_input(
    method: &str,
    accuracy_m: Option<f64>,
    original_fix: Option<(f64, f64)>,
) -> Result<(), AppError> {
    if !matches!(method, "gps" | "gps_adjusted" | "manual") {
        return Err(AppError::unprocessable(
            "invalid_capture_method",
            "El método de captura debe ser 'gps', 'gps_adjusted' o 'manual'.",
        ));
    }
    if let Some(acc) = accuracy_m {
        if !acc.is_finite() || !(0.0..=10000.0).contains(&acc) {
            return Err(AppError::unprocessable(
                "invalid_accuracy",
                "La precisión GPS debe estar entre 0 y 10000 metros.",
            ));
        }
    }
    match method {
        "manual" => {
            if accuracy_m.is_some() || original_fix.is_some() {
                return Err(AppError::unprocessable(
                    "invalid_capture_metadata",
                    "Un punto manual no puede registrar precisión GPS ni fix original.",
                ));
            }
        }
        "gps_adjusted" => {
            let Some((olon, olat)) = original_fix else {
                return Err(AppError::unprocessable(
                    "missing_original_fix",
                    "Un punto GPS ajustado debe conservar las coordenadas del fix original.",
                ));
            };
            validate_wgs84(olon, olat)?;
        }
        "gps" => {}
        _ => {}
    }
    Ok(())
}

pub fn validate_hex_color(color: &str) -> Result<String, AppError> {
    let trimmed = color.trim();
    let valid = trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if !valid {
        return Err(AppError::unprocessable(
            "invalid_color",
            "El color debe tener formato hexadecimal #RRGGBB.",
        ));
    }
    Ok(trimmed.to_uppercase())
}

fn validate_slug(raw: &str) -> Result<String, AppError> {
    let s = raw.trim().to_lowercase();
    let valid = s.len() >= 2
        && s.len() <= 48
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !valid {
        return Err(AppError::unprocessable(
            "invalid_slug",
            "El slug debe usar 2–48 caracteres [a-z0-9_] e iniciar con letra.",
        ));
    }
    Ok(s)
}

fn slugify_label(label: &str) -> String {
    let mut out = String::new();
    for ch in label.trim().to_lowercase().chars() {
        let mapped = match ch {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c if c.is_ascii_lowercase() || c.is_ascii_digit() => c,
            _ => '_',
        };
        if mapped == '_' && (out.is_empty() || out.ends_with('_')) {
            continue;
        }
        out.push(mapped);
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.len() >= 2 && trimmed.as_bytes()[0].is_ascii_lowercase() {
        trimmed.chars().take(48).collect()
    } else {
        format!("cat_{}", &Uuid::new_v4().simple().to_string()[..8])
    }
}

pub fn default_villa_candida_marker_types()
-> Vec<(&'static str, &'static str, &'static str, &'static str, i32)> {
    vec![
        ("parque_infantil", "Parque infantil", "trees", "#6ED0CE", 1),
        ("gym", "Gym", "dumbbell", "#E987A6", 2),
        ("bano", "Baño", "bath", "#91CCE0", 3),
        ("anfiteatro", "Anfiteatro", "theater", "#ECA1C6", 4),
        ("pergola", "Pérgola", "tent", "#ECD4A4", 5),
        ("kiosko", "Kiosko", "store", "#EDB474", 6),
        ("parrilla", "Parrilla", "flame", "#FA9486", 7),
        ("huerta", "Huerta", "sprout", "#C7DDA5", 8),
        ("explanada", "Explanada", "square", "#F5F35D", 9),
        ("cancha", "Cancha", "trophy", "#FFA283", 10),
    ]
}

async fn fetch_marker_types(
    pool: &sqlx::PgPool,
    project_id: Uuid,
) -> Result<Vec<MarkerTypeDto>, AppError> {
    let rows = sqlx::query_as::<_, MarkerTypeDto>(
        r#"
        SELECT
            mt.id,
            mt.project_id,
            mt.slug,
            mt.label,
            mt.icon,
            mt.color,
            mt.sort_order,
            mt.active,
            mt.require_photo,
            mt.require_comment,
            mt.max_photos,
            COUNT(gf.id)::bigint AS feature_count,
            mt.created_at,
            mt.updated_at
        FROM marker_types mt
        LEFT JOIN geo_features gf ON gf.marker_type_id = mt.id
        WHERE mt.project_id = $1
        GROUP BY mt.id
        ORDER BY mt.active DESC, mt.sort_order ASC, mt.label ASC
        "#,
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_marker_types(
    user: AuthUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<MarkerTypesListResponse>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;
    let marker_types = fetch_marker_types(&state.pool, project_id).await?;
    Ok(Json(MarkerTypesListResponse { marker_types }))
}

pub async fn create_marker_type(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Json(payload): Json<CreateMarkerTypeRequest>,
) -> Result<(StatusCode, Json<MarkerTypesListResponse>), AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let mut tx = state.pool.begin().await?;
    if payload.seed_default {
        for (slug, label, icon, color, sort_order) in default_villa_candida_marker_types() {
            sqlx::query(
                r#"
                INSERT INTO marker_types (project_id, slug, label, icon, color, sort_order)
                VALUES ($1, $2, $3, $4, $5, $6)
                ON CONFLICT (project_id, slug) DO NOTHING
                "#,
            )
            .bind(project_id)
            .bind(slug)
            .bind(label)
            .bind(icon)
            .bind(color)
            .bind(sort_order)
            .execute(&mut *tx)
            .await?;
        }
        record_audit(
            &mut *tx,
            Some(admin.id),
            "marker_type.seeded_defaults",
            "project",
            Some(project_id),
            json!({ "template": "villa_candida_10" }),
        )
        .await?;
    } else {
        let label = payload
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= 80)
            .ok_or_else(|| {
                AppError::unprocessable(
                    "invalid_label",
                    "La etiqueta debe tener entre 1 y 80 caracteres.",
                )
            })?
            .to_string();
        let slug = match &payload.slug {
            Some(s) => validate_slug(s)?,
            None => slugify_label(&label),
        };
        let color = validate_hex_color(payload.color.as_deref().unwrap_or("#1F5C45"))?;
        let icon = payload
            .icon
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 32)
            .unwrap_or("map-pin")
            .to_string();
        let sort_order = payload.sort_order.unwrap_or(0).clamp(0, 9999);
        let max_photos = payload.max_photos.unwrap_or(5).clamp(0, 10);

        let mt_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO marker_types (project_id, slug, label, icon, color, sort_order, require_photo, require_comment, max_photos)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id
            "#,
        )
        .bind(project_id)
        .bind(&slug)
        .bind(&label)
        .bind(&icon)
        .bind(&color)
        .bind(sort_order)
        .bind(payload.require_photo.unwrap_or(false))
        .bind(payload.require_comment.unwrap_or(false))
        .bind(max_photos)
        .fetch_one(&mut *tx)
        .await?;

        record_audit(
            &mut *tx,
            Some(admin.id),
            "marker_type.created",
            "marker_type",
            Some(mt_id),
            json!({ "project_id": project_id, "slug": slug }),
        )
        .await?;
    }

    tx.commit().await?;
    let marker_types = fetch_marker_types(&state.pool, project_id).await?;
    Ok((
        StatusCode::CREATED,
        Json(MarkerTypesListResponse { marker_types }),
    ))
}

#[derive(FromRow)]
struct CurrentMarkerTypeRow {
    label: String,
    icon: String,
    color: String,
    sort_order: i32,
    active: bool,
    require_photo: bool,
    require_comment: bool,
    max_photos: i32,
}

pub async fn update_marker_type(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, mt_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateMarkerTypeRequest>,
) -> Result<Json<MarkerTypeDto>, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let mut tx = state.pool.begin().await?;
    let cur = sqlx::query_as::<_, CurrentMarkerTypeRow>(
        r#"
        SELECT label, icon, color, sort_order, active, require_photo, require_comment, max_photos
        FROM marker_types
        WHERE id = $1 AND project_id = $2
        FOR UPDATE
        "#,
    )
    .bind(mt_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Categoría no encontrada."))?;

    let label = match &payload.label {
        Some(l) => {
            let t = l.trim();
            if t.is_empty() || t.chars().count() > 80 {
                return Err(AppError::unprocessable(
                    "invalid_label",
                    "La etiqueta debe tener entre 1 y 80 caracteres.",
                ));
            }
            t.to_string()
        }
        None => cur.label,
    };
    let color = match &payload.color {
        Some(c) => validate_hex_color(c)?,
        None => cur.color,
    };
    let icon = match &payload.icon {
        Some(i) if !i.trim().is_empty() && i.trim().len() <= 32 => i.trim().to_string(),
        Some(_) => {
            return Err(AppError::unprocessable(
                "invalid_icon",
                "Nombre de icono inválido.",
            ));
        }
        None => cur.icon,
    };
    let sort_order = payload.sort_order.unwrap_or(cur.sort_order).clamp(0, 9999);
    let active = payload.active.unwrap_or(cur.active);
    let require_photo = payload.require_photo.unwrap_or(cur.require_photo);
    let require_comment = payload.require_comment.unwrap_or(cur.require_comment);
    let max_photos = payload.max_photos.unwrap_or(cur.max_photos).clamp(0, 10);

    sqlx::query(
        r#"
        UPDATE marker_types
        SET label = $3, icon = $4, color = $5, sort_order = $6, active = $7,
            require_photo = $8, require_comment = $9, max_photos = $10, updated_at = now()
        WHERE id = $1 AND project_id = $2
        "#,
    )
    .bind(mt_id)
    .bind(project_id)
    .bind(&label)
    .bind(&icon)
    .bind(&color)
    .bind(sort_order)
    .bind(active)
    .bind(require_photo)
    .bind(require_comment)
    .bind(max_photos)
    .execute(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "marker_type.updated",
        "marker_type",
        Some(mt_id),
        json!({ "project_id": project_id, "active": active }),
    )
    .await?;

    tx.commit().await?;

    let list = fetch_marker_types(&state.pool, project_id).await?;
    let updated = list
        .into_iter()
        .find(|m| m.id == mt_id)
        .ok_or_else(|| AppError::not_found("Categoría no encontrada."))?;
    Ok(Json(updated))
}

pub async fn delete_marker_type(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, mt_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<DeleteMarkerTypeResponse>, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let mut tx = state.pool.begin().await?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM marker_types WHERE id = $1 AND project_id = $2)",
    )
    .bind(mt_id)
    .bind(project_id)
    .fetch_one(&mut *tx)
    .await?;
    if !exists {
        return Err(AppError::not_found("Categoría no encontrada."));
    }

    sqlx::query("SAVEPOINT sp_delete_marker_type")
        .execute(&mut *tx)
        .await?;

    let del = sqlx::query("DELETE FROM marker_types WHERE id = $1 AND project_id = $2")
        .bind(mt_id)
        .bind(project_id)
        .execute(&mut *tx)
        .await;

    match del {
        Ok(_) => {
            sqlx::query("RELEASE SAVEPOINT sp_delete_marker_type")
                .execute(&mut *tx)
                .await?;
            record_audit(
                &mut *tx,
                Some(admin.id),
                "marker_type.deleted",
                "marker_type",
                Some(mt_id),
                json!({ "project_id": project_id }),
            )
            .await?;
            tx.commit().await?;
            Ok(Json(DeleteMarkerTypeResponse {
                action: "deleted",
                message: "Categoría sin puntos asociados eliminada.".to_string(),
                id: mt_id,
            }))
        }
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23503") => {
            sqlx::query("ROLLBACK TO SAVEPOINT sp_delete_marker_type")
                .execute(&mut *tx)
                .await?;
            sqlx::query("RELEASE SAVEPOINT sp_delete_marker_type")
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "UPDATE marker_types SET active = FALSE, updated_at = now() WHERE id = $1 AND project_id = $2",
            )
            .bind(mt_id)
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
            record_audit(
                &mut *tx,
                Some(admin.id),
                "marker_type.deactivated_referenced",
                "marker_type",
                Some(mt_id),
                json!({ "project_id": project_id }),
            )
            .await?;
            tx.commit().await?;
            Ok(Json(DeleteMarkerTypeResponse {
                action: "deactivated",
                message: "La categoría tiene puntos registrados; se desactivó para conservar el historial.".to_string(),
                id: mt_id,
            }))
        }
        Err(err) => Err(AppError::from(err)),
    }
}

fn parse_bbox(raw: &str) -> Result<(f64, f64, f64, f64), AppError> {
    let parts: Vec<f64> = raw
        .split(',')
        .map(|s| s.trim().parse::<f64>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::bad_request("invalid_bbox", "Formato de bbox inválido."))?;
    if parts.len() != 4 {
        return Err(AppError::bad_request(
            "invalid_bbox",
            "bbox requiere 4 valores: minLon,minLat,maxLon,maxLat.",
        ));
    }
    let (min_lon, min_lat, max_lon, max_lat) = (parts[0], parts[1], parts[2], parts[3]);
    validate_wgs84(min_lon, min_lat)?;
    validate_wgs84(max_lon, max_lat)?;
    if min_lon > max_lon || min_lat > max_lat {
        return Err(AppError::bad_request(
            "invalid_bbox",
            "bbox inválido: mínimo mayor que máximo.",
        ));
    }
    Ok((min_lon, min_lat, max_lon, max_lat))
}

#[derive(FromRow)]
struct FeatureRow {
    id: Uuid,
    project_id: Uuid,
    submission_id: Uuid,
    submission_status: String,
    marker_type_id: Uuid,
    category_snapshot: Value,
    lon: f64,
    lat: f64,
    capture_method: String,
    accuracy_m: Option<f64>,
    orig_lon: Option<f64>,
    orig_lat: Option<f64>,
    comment: String,
    revision: i32,
    facilitator_id: Uuid,
    facilitator_name: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct FeaturePhotoRow {
    feature_id: Uuid,
    file_id: Uuid,
    mime_type: String,
    size_bytes: i64,
    width: i32,
    height: i32,
    created_at: DateTime<Utc>,
}

async fn load_feature_photos(
    pool: &sqlx::PgPool,
    feature_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<FileSummaryDto>>, AppError> {
    if feature_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, FeaturePhotoRow>(
        r#"
        SELECT ff.feature_id, f.id AS file_id, f.mime_type, f.size_bytes, f.width, f.height, f.created_at
        FROM feature_files ff
        JOIN files f ON f.id = ff.file_id
        WHERE ff.feature_id = ANY($1)
        ORDER BY ff.sort_order ASC, ff.created_at ASC
        "#,
    )
    .bind(feature_ids)
    .fetch_all(pool)
    .await?;

    let mut map: HashMap<Uuid, Vec<FileSummaryDto>> = HashMap::new();
    for r in rows {
        map.entry(r.feature_id)
            .or_default()
            .push(FileSummaryDto::from_parts(
                r.file_id,
                r.mime_type,
                r.size_bytes,
                r.width,
                r.height,
                r.created_at,
            ));
    }
    Ok(map)
}

fn row_to_geojson(row: FeatureRow, photos: Vec<FileSummaryDto>) -> GeoFeatureDto {
    let original_fix = match (row.orig_lon, row.orig_lat) {
        (Some(olon), Some(olat)) => Some([olon, olat]),
        _ => None,
    };
    GeoFeatureDto {
        feature_type: "Feature",
        id: row.id,
        geometry: GeoJsonPointGeometry {
            geom_type: "Point",
            coordinates: [row.lon, row.lat],
        },
        properties: GeoFeaturePropertiesDto {
            id: row.id,
            project_id: row.project_id,
            submission_id: row.submission_id,
            submission_status: row.submission_status,
            marker_type_id: row.marker_type_id,
            category_snapshot: row.category_snapshot,
            capture_method: row.capture_method,
            accuracy_m: row.accuracy_m,
            original_fix,
            comment: row.comment,
            revision: row.revision,
            facilitator_id: row.facilitator_id,
            facilitator_name: row.facilitator_name,
            photos,
            created_at: row.created_at,
            updated_at: row.updated_at,
        },
    }
}

pub async fn list_features(
    user: AuthUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<FeaturesQuery>,
) -> Result<Json<FeatureCollectionResponse>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;

    let bbox = match &query.bbox {
        Some(raw) if !raw.trim().is_empty() => Some(parse_bbox(raw)?),
        _ => None,
    };
    let status_filter = match &query.status {
        Some(s) if !s.trim().is_empty() => {
            if !matches!(s.as_str(), "draft" | "finalized" | "reviewed" | "archived") {
                return Err(AppError::bad_request("invalid_status", "Estado inválido."));
            }
            Some(s.as_str())
        }
        _ => None,
    };
    let limit = query.limit.unwrap_or(500).clamp(1, 500);
    let fetch_limit = limit + 1;

    let (has_bbox, min_lon, min_lat, max_lon, max_lat) = match bbox {
        Some((a, b, c, d)) => (true, a, b, c, d),
        None => (false, 0.0, 0.0, 0.0, 0.0),
    };

    let mut rows = sqlx::query_as::<_, FeatureRow>(
        r#"
        SELECT
            gf.id,
            gf.project_id,
            gf.submission_id,
            s.status AS submission_status,
            gf.marker_type_id,
            gf.category_snapshot,
            ST_X(gf.geom) AS lon,
            ST_Y(gf.geom) AS lat,
            gf.capture_method,
            gf.accuracy_m,
            ST_X(gf.original_fix) AS orig_lon,
            ST_Y(gf.original_fix) AS orig_lat,
            gf.comment,
            gf.revision,
            s.facilitator_id,
            u.display_name AS facilitator_name,
            gf.created_at,
            gf.updated_at
        FROM geo_features gf
        JOIN submissions s ON s.id = gf.submission_id AND s.project_id = gf.project_id
        JOIN users u ON u.id = s.facilitator_id
        WHERE gf.project_id = $1
          AND ($2 OR s.facilitator_id = $3 OR s.status IN ('finalized', 'reviewed'))
          AND ($4::uuid IS NULL OR gf.marker_type_id = $4)
          AND ($5::uuid IS NULL OR gf.submission_id = $5)
          AND ($6::text IS NULL OR s.status = $6)
          AND (NOT $7 OR ST_Intersects(gf.geom, ST_MakeEnvelope($8, $9, $10, $11, 4326)))
        ORDER BY gf.updated_at DESC
        LIMIT $12
        "#,
    )
    .bind(project_id)
    .bind(user.is_admin())
    .bind(user.id)
    .bind(query.category)
    .bind(query.submission_id)
    .bind(status_filter)
    .bind(has_bbox)
    .bind(min_lon)
    .bind(min_lat)
    .bind(max_lon)
    .bind(max_lat)
    .bind(fetch_limit)
    .fetch_all(&state.pool)
    .await?;

    let truncated = rows.len() > limit as usize;
    if truncated {
        rows.truncate(limit as usize);
    }

    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut photos_map = load_feature_photos(&state.pool, &ids).await?;
    let features = rows
        .into_iter()
        .map(|r| {
            let photos = photos_map.remove(&r.id).unwrap_or_default();
            row_to_geojson(r, photos)
        })
        .collect();

    Ok(Json(FeatureCollectionResponse {
        collection_type: "FeatureCollection",
        truncated,
        features,
    }))
}

pub async fn upsert_feature(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, feature_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpsertFeatureRequest>,
) -> Result<Json<GeoFeatureDto>, AppError> {
    let project = ensure_project_access(&state.pool, &user, project_id).await?;
    let mode_cfg = project
        .config
        .get("participation_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("both");
    if mode_cfg == "survey_only" {
        return Err(AppError::unprocessable(
            "map_disabled_for_project",
            "Este proyecto está configurado en modalidad solo encuesta.",
        ));
    }

    validate_wgs84(payload.lon, payload.lat)?;
    let orig = payload.original_fix.map(|a| (a[0], a[1]));
    validate_capture_input(&payload.capture_method, payload.accuracy_m, orig)?;
    let comment = payload.comment.trim().to_string();
    if comment.chars().count() > 1000 {
        return Err(AppError::unprocessable(
            "comment_too_long",
            "El comentario no puede superar los 1000 caracteres.",
        ));
    }

    let mut tx = state.pool.begin().await?;

    let mt_row: Option<(String, String, String, bool)> = sqlx::query_as(
        "SELECT label, color, icon, active FROM marker_types WHERE id = $1 AND project_id = $2",
    )
    .bind(payload.marker_type_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((mt_label, mt_color, mt_icon, mt_active)) = mt_row else {
        return Err(AppError::not_found(
            "La categoría seleccionada no pertenece a este proyecto.",
        ));
    };

    let snapshot = json!({ "label": mt_label, "color": mt_color, "icon": mt_icon });
    let existing: Option<(Uuid, i32, Uuid, String)> = sqlx::query_as(
        r#"
        SELECT gf.submission_id, gf.revision, s.facilitator_id, s.status
        FROM geo_features gf
        JOIN submissions s ON s.id = gf.submission_id
        WHERE gf.id = $1 AND gf.project_id = $2
        FOR UPDATE
        "#,
    )
    .bind(feature_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (orig_lon, orig_lat) = match orig {
        Some((ol, ola)) => (Some(ol), Some(ola)),
        None => (None, None),
    };

    match existing {
        None => {
            if project.status == "archived" {
                return Err(AppError::conflict(
                    "project_archived",
                    "El proyecto está archivado; no admite nuevos marcadores.",
                ));
            }
            if project.status == "draft" && !user.is_admin() {
                return Err(AppError::conflict(
                    "project_not_active",
                    "El proyecto aún está en borrador.",
                ));
            }
            if !mt_active {
                return Err(AppError::unprocessable(
                    "inactive_marker_type",
                    "Esta categoría está desactivada para nuevos puntos.",
                ));
            }

            let submission_id = match payload.submission_id {
                Some(sid) => {
                    let sub: Option<(Uuid, String)> = sqlx::query_as(
                        "SELECT facilitator_id, status FROM submissions WHERE id = $1 AND project_id = $2 FOR UPDATE",
                    )
                    .bind(sid)
                    .bind(project_id)
                    .fetch_optional(&mut *tx)
                    .await?;
                    let Some((owner_id, sub_status)) = sub else {
                        return Err(AppError::not_found("Relevamiento asociado no encontrado."));
                    };
                    if !user.is_admin() && owner_id != user.id {
                        return Err(AppError::forbidden(
                            "No puedes agregar puntos a un borrador de otro facilitador.",
                        ));
                    }
                    if sub_status != "draft" {
                        return Err(AppError::conflict(
                            "submission_locked",
                            "El relevamiento asociado ya fue finalizado.",
                        ));
                    }
                    sid
                }
                None => {
                    let new_sid = Uuid::new_v4();
                    sqlx::query(
                        r#"
                        INSERT INTO submissions (id, project_id, facilitator_id, participation_mode, status, revision)
                        VALUES ($1, $2, $3, 'anonymous', 'draft', 1)
                        "#,
                    )
                    .bind(new_sid)
                    .bind(project_id)
                    .bind(user.id)
                    .execute(&mut *tx)
                    .await?;
                    new_sid
                }
            };

            sqlx::query(
                r#"
                INSERT INTO geo_features (
                    id, project_id, submission_id, marker_type_id, category_snapshot,
                    geom, capture_method, accuracy_m, original_fix, comment, revision, created_by
                )
                VALUES (
                    $1, $2, $3, $4, $5,
                    ST_SetSRID(ST_MakePoint($6, $7), 4326),
                    $8, $9,
                    CASE WHEN $10::double precision IS NOT NULL AND $11::double precision IS NOT NULL
                        THEN ST_SetSRID(ST_MakePoint($10, $11), 4326)
                        ELSE NULL
                    END,
                    $12, 1, $13
                )
                "#,
            )
            .bind(feature_id)
            .bind(project_id)
            .bind(submission_id)
            .bind(payload.marker_type_id)
            .bind(&snapshot)
            .bind(payload.lon)
            .bind(payload.lat)
            .bind(&payload.capture_method)
            .bind(payload.accuracy_m)
            .bind(orig_lon)
            .bind(orig_lat)
            .bind(&comment)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
        }
        Some((_sid, current_rev, owner_id, sub_status)) => {
            if !user.is_admin() && owner_id != user.id {
                return Err(AppError::forbidden(
                    "Solo puedes editar tus propios marcadores.",
                ));
            }
            if sub_status != "draft" {
                return Err(AppError::conflict(
                    "feature_locked",
                    "El marcador pertenece a un relevamiento finalizado.",
                ));
            }
            if payload.expected_revision != Some(current_rev) {
                return Err(AppError::conflict(
                    "revision_conflict",
                    "El marcador cambió en otro dispositivo.",
                )
                .with_details(json!({ "current_revision": current_rev })));
            }

            sqlx::query(
                r#"
                UPDATE geo_features
                SET marker_type_id = $2,
                    category_snapshot = $3,
                    geom = ST_SetSRID(ST_MakePoint($4, $5), 4326),
                    capture_method = $6,
                    accuracy_m = $7,
                    original_fix = CASE WHEN $8::double precision IS NOT NULL AND $9::double precision IS NOT NULL
                        THEN ST_SetSRID(ST_MakePoint($8, $9), 4326)
                        ELSE NULL
                    END,
                    comment = $10,
                    revision = revision + 1,
                    updated_at = now()
                WHERE id = $1
                "#,
            )
            .bind(feature_id)
            .bind(payload.marker_type_id)
            .bind(&snapshot)
            .bind(payload.lon)
            .bind(payload.lat)
            .bind(&payload.capture_method)
            .bind(payload.accuracy_m)
            .bind(orig_lon)
            .bind(orig_lat)
            .bind(&comment)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;
    fetch_single_feature(&state.pool, project_id, feature_id)
        .await
        .map(Json)
}

pub async fn admin_edit_feature(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, feature_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<AdminEditFeatureRequest>,
) -> Result<Json<GeoFeatureDto>, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let reason = payload.reason.trim();
    if reason.chars().count() < 5 || reason.chars().count() > 500 {
        return Err(AppError::unprocessable(
            "reason_required",
            "Debes indicar un motivo de corrección de 5 a 500 caracteres.",
        ));
    }

    let mut tx = state.pool.begin().await?;
    let cur: Option<(Uuid, Value, f64, f64, String, i32)> = sqlx::query_as(
        r#"
        SELECT marker_type_id, category_snapshot, ST_X(geom), ST_Y(geom), comment, revision
        FROM geo_features
        WHERE id = $1 AND project_id = $2
        FOR UPDATE
        "#,
    )
    .bind(feature_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((cur_mt_id, cur_snap, cur_lon, cur_lat, cur_comment, cur_rev)) = cur else {
        return Err(AppError::not_found("Marcador no encontrado."));
    };
    if let Some(exp) = payload.expected_revision {
        if exp != cur_rev {
            return Err(AppError::conflict(
                "revision_conflict",
                "El marcador fue modificado por otro administrador.",
            )
            .with_details(json!({ "current_revision": cur_rev })));
        }
    }

    let next_lon = payload.lon.unwrap_or(cur_lon);
    let next_lat = payload.lat.unwrap_or(cur_lat);
    validate_wgs84(next_lon, next_lat)?;

    let next_comment = match &payload.comment {
        Some(c) => {
            let t = c.trim().to_string();
            if t.chars().count() > 1000 {
                return Err(AppError::unprocessable(
                    "comment_too_long",
                    "El comentario no puede superar los 1000 caracteres.",
                ));
            }
            t
        }
        None => cur_comment,
    };

    let (next_mt_id, next_snap) = match payload.marker_type_id {
        Some(mt_id) if mt_id != cur_mt_id => {
            let mt: Option<(String, String, String)> = sqlx::query_as(
                "SELECT label, color, icon FROM marker_types WHERE id = $1 AND project_id = $2",
            )
            .bind(mt_id)
            .bind(project_id)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((l, c, i)) = mt else {
                return Err(AppError::not_found(
                    "Categoría no encontrada en el proyecto.",
                ));
            };
            (mt_id, json!({ "label": l, "color": c, "icon": i }))
        }
        _ => (cur_mt_id, cur_snap),
    };

    sqlx::query(
        r#"
        UPDATE geo_features
        SET marker_type_id = $2,
            category_snapshot = $3,
            geom = ST_SetSRID(ST_MakePoint($4, $5), 4326),
            comment = $6,
            revision = revision + 1,
            updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(feature_id)
    .bind(next_mt_id)
    .bind(&next_snap)
    .bind(next_lon)
    .bind(next_lat)
    .bind(&next_comment)
    .execute(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "feature.admin_edited",
        "geo_feature",
        Some(feature_id),
        json!({ "project_id": project_id, "reason": reason }),
    )
    .await?;

    tx.commit().await?;
    fetch_single_feature(&state.pool, project_id, feature_id)
        .await
        .map(Json)
}

pub async fn delete_feature(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, feature_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;

    let mut tx = state.pool.begin().await?;
    let row: Option<(Uuid, String)> = sqlx::query_as(
        r#"
        SELECT s.facilitator_id, s.status
        FROM geo_features gf
        JOIN submissions s ON s.id = gf.submission_id
        WHERE gf.id = $1 AND gf.project_id = $2
        FOR UPDATE
        "#,
    )
    .bind(feature_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((owner_id, sub_status)) = row else {
        return Err(AppError::not_found("Marcador no encontrado."));
    };
    if !user.is_admin() {
        if owner_id != user.id {
            return Err(AppError::forbidden(
                "Solo puedes eliminar tus propios marcadores.",
            ));
        }
        if sub_status != "draft" {
            return Err(AppError::conflict(
                "feature_locked",
                "No se pueden borrar puntos de un relevamiento finalizado.",
            ));
        }
    }

    let orphan_keys: Vec<(String, String)> = sqlx::query_as(
        r#"
        SELECT f.storage_key, f.thumb_key
        FROM files f
        JOIN feature_files ff ON ff.file_id = f.id
        WHERE ff.feature_id = $1
        "#,
    )
    .bind(feature_id)
    .fetch_all(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        DELETE FROM files f
        USING feature_files ff
        WHERE ff.file_id = f.id AND ff.feature_id = $1
        "#,
    )
    .bind(feature_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM geo_features WHERE id = $1 AND project_id = $2")
        .bind(feature_id)
        .bind(project_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    remove_stored_files(&state.config.upload_dir, &orphan_keys).await;
    Ok(Json(json!({ "ok": true, "id": feature_id })))
}

async fn fetch_single_feature(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    feature_id: Uuid,
) -> Result<GeoFeatureDto, AppError> {
    let row = sqlx::query_as::<_, FeatureRow>(
        r#"
        SELECT
            gf.id,
            gf.project_id,
            gf.submission_id,
            s.status AS submission_status,
            gf.marker_type_id,
            gf.category_snapshot,
            ST_X(gf.geom) AS lon,
            ST_Y(gf.geom) AS lat,
            gf.capture_method,
            gf.accuracy_m,
            ST_X(gf.original_fix) AS orig_lon,
            ST_Y(gf.original_fix) AS orig_lat,
            gf.comment,
            gf.revision,
            s.facilitator_id,
            u.display_name AS facilitator_name,
            gf.created_at,
            gf.updated_at
        FROM geo_features gf
        JOIN submissions s ON s.id = gf.submission_id AND s.project_id = gf.project_id
        JOIN users u ON u.id = s.facilitator_id
        WHERE gf.id = $1 AND gf.project_id = $2
        "#,
    )
    .bind(feature_id)
    .bind(project_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("Marcador no encontrado."))?;

    let mut photos_map = load_feature_photos(pool, &[row.id]).await?;
    let photos = photos_map.remove(&row.id).unwrap_or_default();
    Ok(row_to_geojson(row, photos))
}
