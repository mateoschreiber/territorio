use axum::Json;
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use chrono::{DateTime, Utc};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use std::io::Cursor;
use std::path::{Component, PathBuf};
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;
use crate::modules::auth::AuthUser;
use crate::modules::forms::{FormSchema, QuestionType};
use crate::modules::projects::ensure_project_access;

pub const MAX_UPLOAD_BYTES: usize = 15 * 1024 * 1024;
pub const MAX_FULL_DIM: u32 = 2048;
pub const MAX_THUMB_DIM: u32 = 320;
const MAX_RESPONSE_FILES_PER_QUESTION: i64 = 5;

#[derive(Clone, Debug, Serialize)]
pub struct FileSummaryDto {
    pub id: Uuid,
    pub mime_type: String,
    pub size_bytes: i64,
    pub width: i32,
    pub height: i32,
    pub url: String,
    pub thumb_url: String,
    pub created_at: DateTime<Utc>,
}

impl FileSummaryDto {
    pub fn from_parts(
        id: Uuid,
        mime_type: String,
        size_bytes: i64,
        width: i32,
        height: i32,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            mime_type,
            size_bytes,
            width,
            height,
            url: format!("/api/v1/files/{id}"),
            thumb_url: format!("/api/v1/files/{id}?variant=thumb"),
            created_at,
        }
    }
}

pub struct ProcessedImage {
    pub full_bytes: Vec<u8>,
    pub thumb_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
}

fn encode_rgb_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, AppError> {
    let rgb = img.to_rgb8();
    let mut out = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .encode_image(&rgb)
        .map_err(|e| AppError::internal(format!("jpeg encode error: {e}")))?;
    Ok(out.into_inner())
}

pub fn process_image_bytes(raw: &[u8]) -> Result<ProcessedImage, AppError> {
    if raw.is_empty() {
        return Err(AppError::unprocessable(
            "empty_file",
            "El archivo está vacío.",
        ));
    }
    if raw.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::unprocessable(
            "file_too_large",
            "La fotografía supera el máximo permitido de 15 MB.",
        ));
    }

    let format = image::guess_format(raw).map_err(|_| {
        AppError::unprocessable(
            "invalid_image_type",
            "El archivo no es una imagen válida (solo JPEG, PNG o WebP).",
        )
    })?;

    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Err(AppError::unprocessable(
            "invalid_image_type",
            "Formato no admitido. Usa JPEG, PNG o WebP.",
        ));
    }

    let mut decoder = ImageReader::with_format(Cursor::new(raw), format)
        .into_decoder()
        .map_err(|_| {
            AppError::unprocessable(
                "corrupt_image",
                "No se pudo decodificar la imagen seleccionada.",
            )
        })?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(|_| {
        AppError::unprocessable(
            "corrupt_image",
            "No se pudo decodificar la imagen seleccionada.",
        )
    })?;
    decoded.apply_orientation(orientation);

    let resized = if decoded.width() > MAX_FULL_DIM || decoded.height() > MAX_FULL_DIM {
        decoded.resize(MAX_FULL_DIM, MAX_FULL_DIM, FilterType::Triangle)
    } else {
        decoded
    };

    let width = resized.width();
    let height = resized.height();
    let full_bytes = encode_rgb_jpeg(&resized, 82)?;

    let thumb = if width > MAX_THUMB_DIM || height > MAX_THUMB_DIM {
        resized.resize(MAX_THUMB_DIM, MAX_THUMB_DIM, FilterType::Triangle)
    } else {
        resized
    };
    let thumb_bytes = encode_rgb_jpeg(&thumb, 75)?;

    let sha256 = hex::encode(Sha256::digest(&full_bytes));
    Ok(ProcessedImage {
        full_bytes,
        thumb_bytes,
        width,
        height,
        sha256,
    })
}

fn safe_storage_path(base: &PathBuf, rel: &str) -> Result<PathBuf, AppError> {
    let rel_path = std::path::Path::new(rel);
    if rel_path.is_absolute()
        || rel_path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(AppError::internal("unsafe storage key"));
    }
    Ok(base.join(rel_path))
}

async fn write_file_atomic(path: &PathBuf, bytes: &[u8]) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(AppError::internal)?;
    }
    let tmp = path.with_extension("tmp");
    tokio::fs::write(&tmp, bytes)
        .await
        .map_err(AppError::internal)?;
    tokio::fs::rename(&tmp, path)
        .await
        .map_err(AppError::internal)?;
    Ok(())
}

pub async fn remove_stored_files(base: &PathBuf, keys: &[(String, String)]) {
    for (storage_key, thumb_key) in keys {
        if let Ok(p) = safe_storage_path(base, storage_key) {
            let _ = tokio::fs::remove_file(p).await;
        }
        if let Ok(p) = safe_storage_path(base, thumb_key) {
            let _ = tokio::fs::remove_file(p).await;
        }
    }
}

pub async fn upload_feature_photo(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, feature_id)): Path<(Uuid, Uuid)>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<FileSummaryDto>), AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;

    let row: Option<(Uuid, String, i32)> = sqlx::query_as(
        r#"
        SELECT s.facilitator_id, s.status, mt.max_photos
        FROM geo_features gf
        JOIN submissions s ON s.id = gf.submission_id AND s.project_id = gf.project_id
        JOIN marker_types mt ON mt.id = gf.marker_type_id AND mt.project_id = gf.project_id
        WHERE gf.id = $1 AND gf.project_id = $2
        "#,
    )
    .bind(feature_id)
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?;

    let Some((owner_id, sub_status, max_photos)) = row else {
        return Err(AppError::not_found("Punto geográfico no encontrado."));
    };
    if !user.is_admin() && owner_id != user.id {
        return Err(AppError::forbidden(
            "Solo puedes adjuntar fotos a tus propios puntos.",
        ));
    }
    if sub_status != "draft" && !user.is_admin() {
        return Err(AppError::conflict(
            "feature_locked",
            "Este relevamiento ya fue finalizado.",
        ));
    }

    let current_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM feature_files WHERE feature_id = $1 AND project_id = $2",
    )
    .bind(feature_id)
    .bind(project_id)
    .fetch_one(&state.pool)
    .await?;
    if current_count >= i64::from(max_photos) {
        return Err(AppError::unprocessable(
            "max_photos_exceeded",
            format!("Esta categoría admite hasta {max_photos} fotografía(s) por punto."),
        ));
    }

    let mut file_bytes: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|err| map_multipart_err("next_field", &err))?
    {
        if field.name() == Some("file") {
            let data = field
                .bytes()
                .await
                .map_err(|err| map_multipart_err("field.bytes", &err))?;
            file_bytes = Some(data.to_vec());
            break;
        }
    }

    let raw = file_bytes
        .ok_or_else(|| AppError::bad_request("missing_file", "Debes adjuntar el campo 'file'."))?;

    let processed = tokio::task::spawn_blocking(move || process_image_bytes(&raw))
        .await
        .map_err(AppError::internal)??;

    let file_id = Uuid::new_v4();
    let storage_key = format!("{project_id}/{file_id}.jpg");
    let thumb_key = format!("{project_id}/{file_id}_thumb.jpg");
    let full_path = safe_storage_path(&state.config.upload_dir, &storage_key)?;
    let thumb_path = safe_storage_path(&state.config.upload_dir, &thumb_key)?;

    write_file_atomic(&full_path, &processed.full_bytes).await?;
    if let Err(err) = write_file_atomic(&thumb_path, &processed.thumb_bytes).await {
        let _ = tokio::fs::remove_file(&full_path).await;
        return Err(err);
    }

    let size_bytes = processed.full_bytes.len() as i64;
    let width = processed.width as i32;
    let height = processed.height as i32;

    let db_res: Result<DateTime<Utc>, AppError> = async {
        let mut tx = state.pool.begin().await?;
        let locked_row: Option<(Uuid, String, i32)> = sqlx::query_as(
            r#"
            SELECT s.facilitator_id, s.status, mt.max_photos
            FROM geo_features gf
            JOIN submissions s ON s.id = gf.submission_id AND s.project_id = gf.project_id
            JOIN marker_types mt ON mt.id = gf.marker_type_id AND mt.project_id = gf.project_id
            WHERE gf.id = $1 AND gf.project_id = $2
            FOR UPDATE OF gf, s
            "#,
        )
        .bind(feature_id)
        .bind(project_id)
        .fetch_optional(&mut *tx)
        .await?;

        let Some((locked_owner, locked_status, locked_max)) = locked_row else {
            return Err(AppError::not_found("Punto geográfico no encontrado."));
        };
        if !user.is_admin() && locked_owner != user.id {
            return Err(AppError::forbidden(
                "Solo puedes adjuntar fotos a tus propios puntos.",
            ));
        }
        if locked_status != "draft" && !user.is_admin() {
            return Err(AppError::conflict(
                "feature_locked",
                "Este relevamiento ya fue finalizado.",
            ));
        }

        let locked_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM feature_files WHERE feature_id = $1 AND project_id = $2",
        )
        .bind(feature_id)
        .bind(project_id)
        .fetch_one(&mut *tx)
        .await?;
        if locked_count >= i64::from(locked_max) {
            return Err(AppError::unprocessable(
                "max_photos_exceeded",
                format!("Esta categoría admite hasta {locked_max} fotografía(s) por punto."),
            ));
        }

        let created_at: DateTime<Utc> = sqlx::query_scalar(
            r#"
            INSERT INTO files (id, project_id, uploaded_by, mime_type, size_bytes, width, height, storage_key, thumb_key, sha256)
            VALUES ($1, $2, $3, 'image/jpeg', $4, $5, $6, $7, $8, $9)
            RETURNING created_at
            "#,
        )
        .bind(file_id)
        .bind(project_id)
        .bind(user.id)
        .bind(size_bytes)
        .bind(width)
        .bind(height)
        .bind(&storage_key)
        .bind(&thumb_key)
        .bind(&processed.sha256)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO feature_files (feature_id, file_id, project_id, sort_order)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(feature_id)
        .bind(file_id)
        .bind(project_id)
        .bind(locked_count as i32)
        .execute(&mut *tx)
        .await?;

        if locked_status != "draft" {
            record_audit(
                &mut *tx,
                Some(user.id),
                "file.admin_uploaded",
                "file",
                Some(file_id),
                json!({
                    "project_id": project_id,
                    "feature_id": feature_id,
                    "submission_status": locked_status
                }),
            )
            .await?;
        }

        tx.commit().await?;
        Ok(created_at)
    }
    .await;

    let created_at = match db_res {
        Ok(ts) => ts,
        Err(err) => {
            remove_stored_files(&state.config.upload_dir, &[(storage_key, thumb_key)]).await;
            return Err(err);
        }
    };

    Ok((
        StatusCode::CREATED,
        Json(FileSummaryDto::from_parts(
            file_id,
            "image/jpeg".to_string(),
            size_bytes,
            width,
            height,
            created_at,
        )),
    ))
}

pub async fn upload_response_file(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, submission_id)): Path<(Uuid, Uuid)>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<FileSummaryDto>), AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;

    let sub: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT facilitator_id, status FROM submissions WHERE id = $1 AND project_id = $2",
    )
    .bind(submission_id)
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?;

    let Some((owner_id, sub_status)) = sub else {
        return Err(AppError::not_found(
            "Guarda el borrador del relevamiento antes de subir adjuntos.",
        ));
    };
    if !user.is_admin() && owner_id != user.id {
        return Err(AppError::forbidden(
            "Solo puedes adjuntar archivos a tus propios relevamientos.",
        ));
    }
    if sub_status != "draft" && !user.is_admin() {
        return Err(AppError::conflict(
            "submission_locked",
            "Este relevamiento ya fue finalizado.",
        ));
    }

    let mut question_id: Option<String> = None;
    let mut file_bytes: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|err| map_multipart_err("next_field", &err))?
    {
        match field.name() {
            Some("question_id") => {
                let text = field.text().await.unwrap_or_default();
                let trimmed = text.trim();
                if !trimmed.is_empty() && trimmed.len() <= 64 {
                    question_id = Some(trimmed.to_string());
                }
            }
            Some("file") => {
                let data = field
                    .bytes()
                    .await
                    .map_err(|err| map_multipart_err("field.bytes", &err))?;
                file_bytes = Some(data.to_vec());
            }
            _ => {}
        }
    }

    let q_id = question_id.ok_or_else(|| {
        AppError::bad_request("missing_question_id", "Debes indicar 'question_id'.")
    })?;
    let schema_json: Option<serde_json::Value> = sqlx::query_scalar(
        r#"
        SELECT fv.schema_json
        FROM survey_responses sr
        JOIN form_versions fv ON fv.id = sr.form_version_id
        WHERE sr.submission_id = $1 AND sr.project_id = $2
        "#,
    )
    .bind(submission_id)
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?;

    let valid_file_question = schema_json
        .and_then(|val| serde_json::from_value::<FormSchema>(val).ok())
        .map(|schema| {
            schema.sections.iter().any(|sec| {
                sec.questions
                    .iter()
                    .any(|q| q.id == q_id && q.question_type == QuestionType::File)
            })
        })
        .unwrap_or(false);

    if !valid_file_question {
        return Err(AppError::unprocessable(
            "invalid_question_id",
            "La pregunta indicada no admite adjuntos en este formulario.",
        ));
    }

    let raw = file_bytes
        .ok_or_else(|| AppError::bad_request("missing_file", "Debes adjuntar el campo 'file'."))?;

    let existing_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM response_files WHERE submission_id = $1 AND project_id = $2 AND question_id = $3",
    )
    .bind(submission_id)
    .bind(project_id)
    .bind(&q_id)
    .fetch_one(&state.pool)
    .await?;
    if existing_count >= MAX_RESPONSE_FILES_PER_QUESTION {
        return Err(AppError::unprocessable(
            "max_files_exceeded",
            "Máximo de 5 archivos por pregunta alcanzado.",
        ));
    }

    let processed = tokio::task::spawn_blocking(move || process_image_bytes(&raw))
        .await
        .map_err(AppError::internal)??;

    let file_id = Uuid::new_v4();
    let storage_key = format!("{project_id}/{file_id}.jpg");
    let thumb_key = format!("{project_id}/{file_id}_thumb.jpg");
    let full_path = safe_storage_path(&state.config.upload_dir, &storage_key)?;
    let thumb_path = safe_storage_path(&state.config.upload_dir, &thumb_key)?;

    write_file_atomic(&full_path, &processed.full_bytes).await?;
    if let Err(err) = write_file_atomic(&thumb_path, &processed.thumb_bytes).await {
        let _ = tokio::fs::remove_file(&full_path).await;
        return Err(err);
    }

    let size_bytes = processed.full_bytes.len() as i64;
    let width = processed.width as i32;
    let height = processed.height as i32;

    let db_res: Result<DateTime<Utc>, AppError> = async {
        let mut tx = state.pool.begin().await?;
        let locked_sub: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT facilitator_id, status FROM submissions WHERE id = $1 AND project_id = $2 FOR UPDATE",
        )
        .bind(submission_id)
        .bind(project_id)
        .fetch_optional(&mut *tx)
        .await?;

        let Some((locked_owner, locked_status)) = locked_sub else {
            return Err(AppError::not_found(
                "Guarda el borrador del relevamiento antes de subir adjuntos.",
            ));
        };
        if !user.is_admin() && locked_owner != user.id {
            return Err(AppError::forbidden(
                "Solo puedes adjuntar archivos a tus propios relevamientos.",
            ));
        }
        if locked_status != "draft" && !user.is_admin() {
            return Err(AppError::conflict(
                "submission_locked",
                "Este relevamiento ya fue finalizado.",
            ));
        }

        let locked_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM response_files WHERE submission_id = $1 AND project_id = $2 AND question_id = $3",
        )
        .bind(submission_id)
        .bind(project_id)
        .bind(&q_id)
        .fetch_one(&mut *tx)
        .await?;
        if locked_count >= MAX_RESPONSE_FILES_PER_QUESTION {
            return Err(AppError::unprocessable(
                "max_files_exceeded",
                "Máximo de 5 archivos por pregunta alcanzado.",
            ));
        }

        let created_at: DateTime<Utc> = sqlx::query_scalar(
            r#"
            INSERT INTO files (id, project_id, uploaded_by, mime_type, size_bytes, width, height, storage_key, thumb_key, sha256)
            VALUES ($1, $2, $3, 'image/jpeg', $4, $5, $6, $7, $8, $9)
            RETURNING created_at
            "#,
        )
        .bind(file_id)
        .bind(project_id)
        .bind(user.id)
        .bind(size_bytes)
        .bind(width)
        .bind(height)
        .bind(&storage_key)
        .bind(&thumb_key)
        .bind(&processed.sha256)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO response_files (submission_id, file_id, project_id, question_id)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(submission_id)
        .bind(file_id)
        .bind(project_id)
        .bind(&q_id)
        .execute(&mut *tx)
        .await?;

        if locked_status != "draft" {
            record_audit(
                &mut *tx,
                Some(user.id),
                "file.admin_uploaded",
                "file",
                Some(file_id),
                json!({
                    "project_id": project_id,
                    "submission_id": submission_id,
                    "question_id": q_id,
                    "submission_status": locked_status
                }),
            )
            .await?;
        }

        tx.commit().await?;
        Ok(created_at)
    }
    .await;

    let created_at = match db_res {
        Ok(ts) => ts,
        Err(err) => {
            remove_stored_files(&state.config.upload_dir, &[(storage_key, thumb_key)]).await;
            return Err(err);
        }
    };

    Ok((
        StatusCode::CREATED,
        Json(FileSummaryDto::from_parts(
            file_id,
            "image/jpeg".to_string(),
            size_bytes,
            width,
            height,
            created_at,
        )),
    ))
}

#[derive(Deserialize)]
pub struct FileQuery {
    pub variant: Option<String>,
}

#[derive(FromRow)]
struct FileFetchRow {
    project_id: Uuid,
    uploaded_by: Uuid,
    mime_type: String,
    storage_key: String,
    thumb_key: String,
}

pub async fn get_file(
    user: AuthUser,
    State(state): State<AppState>,
    Path(file_id): Path<Uuid>,
    Query(query): Query<FileQuery>,
) -> Result<Response, AppError> {
    let file = sqlx::query_as::<_, FileFetchRow>(
        "SELECT project_id, uploaded_by, mime_type, storage_key, thumb_key FROM files WHERE id = $1",
    )
    .bind(file_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::not_found("Archivo no encontrado."))?;

    ensure_project_access(&state.pool, &user, file.project_id).await?;

    if !user.is_admin() && file.uploaded_by != user.id {
        let visible: bool = sqlx::query_scalar(
            r#"
            SELECT
                EXISTS(
                    SELECT 1 FROM feature_files ff
                    JOIN geo_features gf ON gf.id = ff.feature_id
                    JOIN submissions s ON s.id = gf.submission_id
                    WHERE ff.file_id = $1 AND (s.facilitator_id = $2 OR s.status IN ('finalized', 'reviewed'))
                )
                OR EXISTS(
                    SELECT 1 FROM response_files rf
                    JOIN submissions s ON s.id = rf.submission_id
                    WHERE rf.file_id = $1 AND (s.facilitator_id = $2 OR s.status IN ('finalized', 'reviewed'))
                )
            "#,
        )
        .bind(file_id)
        .bind(user.id)
        .fetch_one(&state.pool)
        .await?;

        if !visible {
            return Err(AppError::forbidden(
                "No tienes permiso para acceder a esta fotografía en borrador.",
            ));
        }
    }

    let key = if query.variant.as_deref() == Some("thumb") {
        &file.thumb_key
    } else {
        &file.storage_key
    };
    let path = safe_storage_path(&state.config.upload_dir, key)?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| AppError::not_found("El archivo físico no está disponible."))?;

    let mut resp = Response::new(Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;
    if let Ok(ct) = HeaderValue::from_str(&file.mime_type) {
        resp.headers_mut().insert(CONTENT_TYPE, ct);
    }
    resp.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    resp.headers_mut().insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(resp)
}

fn map_multipart_err(stage: &str, err: &axum::extract::multipart::MultipartError) -> AppError {
    tracing::warn!(
        "multipart error at {stage}: status={} msg={err}",
        err.status()
    );
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return AppError::unprocessable(
            "file_too_large",
            "La fotografía supera el máximo permitido de 15 MB.",
        );
    }
    AppError::bad_request("invalid_multipart", "No se pudo leer el archivo.")
}

pub async fn delete_file(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, file_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;

    let mut tx = state.pool.begin().await?;
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT uploaded_by, storage_key, thumb_key FROM files WHERE id = $1 AND project_id = $2 FOR UPDATE",
    )
    .bind(file_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((uploaded_by, storage_key, thumb_key)) = row else {
        return Err(AppError::not_found("Archivo no encontrado."));
    };

    if !user.is_admin() && uploaded_by != user.id {
        return Err(AppError::forbidden(
            "Solo puedes eliminar archivos subidos por ti.",
        ));
    }

    let has_locked_parent: bool = sqlx::query_scalar(
        r#"
        SELECT
            EXISTS(
                SELECT 1 FROM feature_files ff
                JOIN geo_features gf ON gf.id = ff.feature_id
                JOIN submissions s ON s.id = gf.submission_id
                WHERE ff.file_id = $1 AND s.status <> 'draft'
            )
            OR EXISTS(
                SELECT 1 FROM response_files rf
                JOIN submissions s ON s.id = rf.submission_id
                WHERE rf.file_id = $1 AND s.status <> 'draft'
            )
        "#,
    )
    .bind(file_id)
    .fetch_one(&mut *tx)
    .await?;

    if has_locked_parent && !user.is_admin() {
        return Err(AppError::conflict(
            "submission_locked",
            "No se pueden borrar fotos de un relevamiento finalizado.",
        ));
    }

    sqlx::query("DELETE FROM files WHERE id = $1 AND project_id = $2")
        .bind(file_id)
        .bind(project_id)
        .execute(&mut *tx)
        .await?;

    if has_locked_parent {
        record_audit(
            &mut *tx,
            Some(user.id),
            "file.admin_deleted",
            "file",
            Some(file_id),
            json!({ "project_id": project_id }),
        )
        .await?;
    }

    tx.commit().await?;
    remove_stored_files(&state.config.upload_dir, &[(storage_key, thumb_key)]).await;
    Ok(Json(serde_json::json!({ "ok": true, "id": file_id })))
}
