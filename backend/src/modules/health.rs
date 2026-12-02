use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Serialize;

use crate::AppState;

#[derive(Serialize)]
pub struct HealthResponse {
    status: &'static str,
}

#[derive(Serialize)]
struct ReadyResponse {
    status: &'static str,
    database: &'static str,
    postgis: Option<String>,
    uploads_dir: &'static str,
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

pub async fn ready(State(state): State<AppState>) -> impl IntoResponse {
    let db_check: Result<String, sqlx::Error> = sqlx::query_scalar("SELECT PostGIS_Version()")
        .fetch_one(&state.pool)
        .await;

    let uploads_ok = tokio::fs::metadata(&state.config.upload_dir)
        .await
        .map(|m| m.is_dir())
        .unwrap_or(false);

    match (db_check, uploads_ok) {
        (Ok(postgis_ver), true) => (
            StatusCode::OK,
            Json(ReadyResponse {
                status: "ready",
                database: "ok",
                postgis: Some(postgis_ver),
                uploads_dir: "ok",
            }),
        ),
        (Ok(postgis_ver), false) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ReadyResponse {
                status: "degraded",
                database: "ok",
                postgis: Some(postgis_ver),
                uploads_dir: "unavailable",
            }),
        ),
        (Err(_), _) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ReadyResponse {
                status: "unavailable",
                database: "error",
                postgis: None,
                uploads_dir: if uploads_ok { "ok" } else { "unavailable" },
            }),
        ),
    }
}
