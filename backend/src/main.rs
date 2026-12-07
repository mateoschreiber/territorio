mod config;
mod db;
mod error;
mod modules;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{delete, get, patch, post};
use sqlx::PgPool;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::config::AppConfig;
use crate::modules::auth::{self, LoginRateLimiter};
use crate::modules::{exports, files, forms, health, map, projects, submissions, users};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: AppConfig,
    pub rate_limiter: LoginRateLimiter,
    pub export_semaphore: Arc<Semaphore>,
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
                export_semaphore: Arc::new(Semaphore::new(2)),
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
        .route("/projects/{id}/summary", get(projects::project_summary))
        .route("/projects/{id}/archive", post(projects::archive_project))
        .route("/projects/{id}/clone", post(projects::clone_project))
        .route(
            "/projects/{id}/members",
            get(projects::list_members).post(projects::add_member),
        )
        .route(
            "/projects/{id}/members/{user_id}",
            delete(projects::remove_member),
        )
        .route(
            "/projects/{project_id}/forms",
            get(forms::list_forms).post(forms::create_form),
        )
        .route(
            "/projects/{project_id}/forms/{form_id}",
            get(forms::get_form),
        )
        .route(
            "/projects/{project_id}/forms/{form_id}/versions",
            post(forms::create_version),
        )
        .route(
            "/projects/{project_id}/forms/{form_id}/versions/{version_id}",
            patch(forms::update_version),
        )
        .route(
            "/projects/{project_id}/forms/{form_id}/versions/{version_id}/publish",
            post(forms::publish_version),
        )
        .route(
            "/projects/{project_id}/submissions",
            get(submissions::list_submissions).post(submissions::create_submission),
        )
        .route(
            "/projects/{project_id}/submissions/purge",
            post(submissions::purge_project_submissions),
        )
        .route(
            "/projects/{project_id}/submissions/{submission_id}",
            get(submissions::get_submission)
                .put(submissions::upsert_submission)
                .patch(submissions::update_submission_meta)
                .delete(submissions::delete_submission),
        )
        .route(
            "/projects/{project_id}/submissions/{submission_id}/finalize",
            post(submissions::finalize_submission),
        )
        .route(
            "/projects/{project_id}/submissions/{submission_id}/admin-edit",
            patch(submissions::admin_edit_submission),
        )
        .route(
            "/projects/{project_id}/marker-types",
            get(map::list_marker_types).post(map::create_marker_type),
        )
        .route(
            "/projects/{project_id}/marker-types/{mt_id}",
            patch(map::update_marker_type).delete(map::delete_marker_type),
        )
        .route("/projects/{project_id}/features", get(map::list_features))
        .route(
            "/projects/{project_id}/features/{feature_id}",
            axum::routing::put(map::upsert_feature).delete(map::delete_feature),
        )
        .route(
            "/projects/{project_id}/features/{feature_id}/admin-edit",
            patch(map::admin_edit_feature),
        )
        .route("/files/{file_id}", get(files::get_file))
        .route(
            "/projects/{project_id}/files/{file_id}",
            delete(files::delete_file),
        )
        .route(
            "/projects/{project_id}/exports/geojson",
            get(exports::export_geojson),
        )
        .route(
            "/projects/{project_id}/exports/csv",
            get(exports::export_csv),
        )
        .route(
            "/projects/{project_id}/exports/xlsx",
            get(exports::export_xlsx),
        )
        .route(
            "/projects/{project_id}/exports/gpkg",
            get(exports::export_gpkg),
        );

    let upload_api = Router::new()
        .route(
            "/projects/{project_id}/features/{feature_id}/photos",
            post(files::upload_feature_photo),
        )
        .route(
            "/projects/{project_id}/submissions/{submission_id}/files",
            post(files::upload_response_file),
        )
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .layer(RequestBodyLimitLayer::new(16 * 1024 * 1024));

    Router::new()
        .nest(
            "/api/v1",
            api.layer(RequestBodyLimitLayer::new(1024 * 1024))
                .merge(upload_api),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::csrf_origin_guard,
        ))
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
        LoginRateLimiter, extract_origin_from_referer, generate_session_token, hash_password,
        hash_token, origin_matches, validate_login_format, validate_password_strength,
        verify_password,
    };
    use crate::modules::forms::{
        ConditionOperator, ConditionRule, FormQuestion, FormSchema, FormSection, QuestionOption,
        QuestionType, validate_answers, validate_form_schema,
    };
    use crate::modules::projects::merge_and_validate_project_config;
    use serde_json::json;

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
    fn session_token_rate_limiter_and_csrf_rules() {
        let (raw, hashed) = generate_session_token();
        assert_ne!(raw, hashed);
        assert_eq!(hash_token(&raw), hashed);

        let rl = LoginRateLimiter::default();
        for _ in 0..10 {
            assert!(rl.check_allowed("10.0.0.1", "ana").is_ok());
            rl.record_failure("10.0.0.1", "ana");
        }
        assert!(rl.check_allowed("10.0.0.1", "ana").is_err());
        rl.clear_account("10.0.0.1", "ana");
        assert!(rl.check_allowed("10.0.0.1", "ana").is_ok());

        for i in 0..30 {
            rl.record_failure("10.0.0.1", &format!("user{i}"));
        }
        assert!(rl.check_allowed("10.0.0.1", "otro").is_err());

        assert!(origin_matches(
            "https://app.ejemplo.org",
            &[],
            Some("app.ejemplo.org"),
            true
        ));
        assert!(!origin_matches(
            "http://app.ejemplo.org",
            &[],
            Some("app.ejemplo.org"),
            true
        ));
        assert!(origin_matches(
            "http://localhost:8080",
            &[],
            Some("localhost:8080"),
            false
        ));
        assert_eq!(
            extract_origin_from_referer("https://app.ejemplo.org/proyectos"),
            Some("https://app.ejemplo.org".to_string())
        );
        assert!(extract_origin_from_referer("not-a-url").is_none());
    }

    #[test]
    fn project_config_merge_and_validation() {
        let initial = merge_and_validate_project_config(
            None,
            Some(json!({ "participation_mode": "survey_only", "allow_anonymous": false })),
        )
        .unwrap();
        assert_eq!(initial["participation_mode"], "survey_only");
        assert_eq!(initial["allow_anonymous"], false);

        let merged = merge_and_validate_project_config(
            Some(&initial),
            Some(json!({ "participation_mode": "both" })),
        )
        .unwrap();
        assert_eq!(merged["allow_anonymous"], false);

        assert!(
            merge_and_validate_project_config(None, Some(json!({ "allow_anonymous": "no" })))
                .is_err()
        );
        assert!(
            merge_and_validate_project_config(
                None,
                Some(json!({ "map": { "center": [-55.8569, -27.3334], "zoom": 14, "basemap": "editorial" } }))
            )
            .is_ok()
        );
        assert!(
            merge_and_validate_project_config(
                None,
                Some(json!({ "map": { "basemap": "invalid" } }))
            )
            .is_err()
        );
    }

    #[test]
    fn form_schema_and_conditional_answers() {
        let cond_schema = FormSchema {
            sections: vec![FormSection {
                id: "sec_1".to_string(),
                title: "Sección".to_string(),
                description: None,
                questions: vec![
                    FormQuestion {
                        id: "tiene_bici".to_string(),
                        label: "¿Usa bicicleta?".to_string(),
                        help_text: None,
                        question_type: QuestionType::Boolean,
                        required: true,
                        options: vec![],
                        allow_other: false,
                        scale_min: None,
                        scale_max: None,
                        scale_min_label: None,
                        scale_max_label: None,
                        min_value: None,
                        max_value: None,
                        condition: None,
                    },
                    FormQuestion {
                        id: "tipo_estacionamiento".to_string(),
                        label: "Tipo".to_string(),
                        help_text: None,
                        question_type: QuestionType::SingleChoice,
                        required: true,
                        options: vec![
                            QuestionOption {
                                id: "techo".to_string(),
                                label: "Con techo".to_string(),
                            },
                            QuestionOption {
                                id: "abierto".to_string(),
                                label: "Abierto".to_string(),
                            },
                        ],
                        allow_other: true,
                        scale_min: None,
                        scale_max: None,
                        scale_min_label: None,
                        scale_max_label: None,
                        min_value: None,
                        max_value: None,
                        condition: Some(ConditionRule {
                            question_id: "tiene_bici".to_string(),
                            operator: ConditionOperator::Eq,
                            value: json!(true),
                        }),
                    },
                ],
            }],
        };
        assert!(validate_form_schema(&cond_schema, true).is_ok());
        assert!(validate_answers(&cond_schema, &json!({ "tiene_bici": false }), true).is_ok());
        assert!(validate_answers(&cond_schema, &json!({ "tiene_bici": true }), true).is_err());
        assert!(
            validate_answers(
                &cond_schema,
                &json!({ "tiene_bici": true, "tipo_estacionamiento": "__other__" }),
                true
            )
            .is_err()
        );
        assert!(
            validate_answers(
                &cond_schema,
                &json!({
                    "tiene_bici": true,
                    "tipo_estacionamiento": "__other__",
                    "tipo_estacionamiento__other": "Bicicletero seguro"
                }),
                true
            )
            .is_ok()
        );
        // Clave desconocida debe rechazarse incluso en borrador
        assert!(
            validate_answers(
                &cond_schema,
                &json!({ "tiene_bici": false, "clave_inexistente": "basura" }),
                false
            )
            .is_err()
        );
        // ID terminado en __other debe rechazarse para evitar colisión
        let mut bad_id_schema = cond_schema.clone();
        bad_id_schema.sections[0].questions[0].id = "campo__other".to_string();
        assert!(validate_form_schema(&bad_id_schema, false).is_err());
    }

    #[test]
    fn wgs84_and_capture_metadata_validation() {
        use crate::modules::map::{validate_capture_input, validate_hex_color, validate_wgs84};

        assert!(validate_wgs84(-57.5759, -25.2637).is_ok());
        assert!(validate_wgs84(181.0, -25.0).is_err());
        assert!(validate_wgs84(-57.0, -91.0).is_err());

        assert!(validate_capture_input("manual", None, None).is_ok());
        assert!(validate_capture_input("manual", Some(12.0), None).is_err());
        assert!(validate_capture_input("gps", Some(8.5), None).is_ok());
        assert!(validate_capture_input("gps_adjusted", Some(8.5), None).is_err());
        assert!(validate_capture_input("gps_adjusted", Some(8.5), Some((-57.57, -25.26))).is_ok());

        assert_eq!(validate_hex_color("#6ed0ce").unwrap(), "#6ED0CE");
        assert!(validate_hex_color("red").is_err());
    }

    #[test]
    fn image_processing_resizes_and_strips_exif() {
        use crate::modules::files::{MAX_FULL_DIM, MAX_THUMB_DIM, process_image_bytes};
        use image::{DynamicImage, ImageFormat, RgbImage};
        use std::io::Cursor;

        assert!(process_image_bytes(b"not an image").is_err());

        // Genera PNG 2400x1200 en memoria para probar redimensionado y salida JPEG limpia sin EXIF
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(2400, 1200, |x, _| {
            image::Rgb([(x % 255) as u8, 120, 80])
        }));
        let mut raw = Cursor::new(Vec::new());
        img.write_to(&mut raw, ImageFormat::Png).unwrap();

        let processed = process_image_bytes(raw.get_ref()).unwrap();
        assert!(processed.width <= MAX_FULL_DIM);
        assert!(processed.height <= MAX_FULL_DIM);
        assert!(processed.full_bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert!(!processed.full_bytes.windows(4).any(|w| w == b"Exif"));

        let thumb = image::load_from_memory(&processed.thumb_bytes).unwrap();
        assert!(thumb.width() <= MAX_THUMB_DIM && thumb.height() <= MAX_THUMB_DIM);

        // Verifica que una imagen JPEG con tag EXIF Orientation=6 (rotada 90° CW)
        // intercambie ancho/alto y quede sin metadatos EXIF tras process_image_bytes.
        let src_img = DynamicImage::ImageRgb8(RgbImage::from_fn(200, 100, |_, _| {
            image::Rgb([30, 140, 90])
        }));
        let mut jpeg_raw = Cursor::new(Vec::new());
        src_img.write_to(&mut jpeg_raw, ImageFormat::Jpeg).unwrap();
        let jpeg_bytes = jpeg_raw.into_inner();
        let exif_app1: &[u8] = &[
            0xFF, 0xE1, 0x00, 0x22, b'E', b'x', b'i', b'f', 0x00, 0x00, b'I', b'I', 0x2A, 0x00,
            0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00,
            0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let mut with_exif = Vec::with_capacity(jpeg_bytes.len() + exif_app1.len());
        with_exif.extend_from_slice(&jpeg_bytes[..2]);
        with_exif.extend_from_slice(exif_app1);
        with_exif.extend_from_slice(&jpeg_bytes[2..]);

        let rotated = process_image_bytes(&with_exif).unwrap();
        assert_eq!((rotated.width, rotated.height), (100, 200));
        assert!(!rotated.full_bytes.windows(4).any(|w| w == b"Exif"));
    }

    #[test]
    fn csv_formula_injection_and_submission_identity() {
        use crate::modules::exports::sanitize_csv_cell;
        use crate::modules::submissions::{format_submission_code, normalize_submission_label};

        assert_eq!(sanitize_csv_cell("=SUM(A1:A2)"), "'=SUM(A1:A2)");
        assert_eq!(sanitize_csv_cell("+cmd"), "'+cmd");
        assert_eq!(sanitize_csv_cell("-2+3"), "'-2+3");
        assert_eq!(sanitize_csv_cell("-5"), "-5");
        assert_eq!(sanitize_csv_cell(" -12.5 "), " -12.5 ");
        assert_eq!(sanitize_csv_cell("@evil"), "'@evil");
        assert_eq!(sanitize_csv_cell("  =1+1"), "'  =1+1");
        assert_eq!(sanitize_csv_cell("Plaza Norte"), "Plaza Norte");

        assert_eq!(format_submission_code(1), "REL-001");
        assert_eq!(format_submission_code(42), "REL-042");
        assert_eq!(
            normalize_submission_label(Some("  Relevamiento A  ")).unwrap(),
            "Relevamiento A"
        );
        assert!(normalize_submission_label(Some(&"a".repeat(121))).is_err());
    }
}
