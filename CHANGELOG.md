# Changelog

## Unreleased

### Preparación para producción (`v1.0` virgen, mapa vivo y endurecimiento) (2026-12-03)
- **Estado 100 % virgen**: eliminadas `villa_candida_template()` (`forms.rs`), `default_villa_candida_marker_types()` / `seed_default` (`map.rs`), botones de plantilla/semilla en `/encuestas` y `/mapa`, y el script sintético `scripts/smoke.ps1`. Todo proyecto, formulario y categoría se carga manualmente desde cero.
- **Mapa vectorial vivo (`/mapa`)**: estilo vectorial **OpenFreeMap Liberty** como capa predeterminada (**Mapa**) con fallback automático a **Calles** (OSM) y selector a **Satélite** (Esri World Imagery), conservando capas GeoJSON/clusters en `style.load`.
- **Endurecimiento de producción**: Service Worker `territorio-shell-v3` (navegación HTML *network-first*), `Content-Security-Policy` en `Caddyfile`, `.env.example` separado para local vs. HTTPS automático, scripts `scripts/backup.{sh,ps1}` y `scripts/restore.{sh,ps1}` con verificación `SHA256SUMS`, y `README.md` ejecutivo completo.

### Rediseño UI/UX moderno y Mapa Premium en Encarnación (2026-12-03)
- **Backend (`projects.rs`, `main.rs`)**: endpoint `GET /api/v1/projects/{id}/summary` con conteos reales de relevamientos, encuestas, puntos, fotos, formulario publicado y actividad reciente; centro por defecto en Encarnación (`[-55.8569, -27.3334]`, zoom `14`) y soporte opcional de `config.map.basemap`.
- **Sistema visual y accesibilidad (`app.css`, `ModalDialog.svelte`, `format.ts`)**: tipografía editorial (`Plus Jakarta Sans` + `Inter`) manteniendo la paleta territorial (`#F6F5F0` / `#1F5C45` / `#8F5324`), modales y sheets basados en `<dialog closedby="any">` nativo con contención de scroll y fallback para Safari, tablas responsivas con `@container` y etiquetas 100% en español.
- **Navegación e Inicio (`+layout.svelte`, `+page.svelte`, `login/+page.svelte`)**: eliminación de textos de fase/desarrollo y selector duplicado; inicio operativo con KPIs reales y acceso directo a relevamiento y mapa; toggle accesible de visibilidad de contraseña en `/login` y `/cuentas`.
- **Mapa full-bleed (`/mapa`)**: apertura por defecto en Encarnación / Villa Cándida, selector de mapa base (**Claro** OSM desaturado / **Calles** OSM / **Satélite**), barra de búsqueda y chips de categorías flotantes, pin central de precisión, drawer flotante en escritorio, sheet nativo en móvil y lightbox `<dialog>` para fotografías.
- **Proyectos, cuentas y encuestas**: formularios de alta/edición/clonación/equipo movidos a `<ModalDialog>`, estado vacío accionable en `/encuestas` cuando falta formulario publicado.

### Fase 3 — Mapa, GPS y fotografías privadas (2026-12-03)
- **Migración `0003_map_photos.sql`**: `marker_types`, `geo_features` (Point EPSG:4326 con índice GiST y restricciones de `capture_method`/`accuracy_m`/`original_fix`), `files`, `feature_files` y `response_files` con aislamiento por `project_id`.
- **Backend (`map.rs`, `files.rs`, `submissions.rs`)**: CRUD y seed de las 10 categorías base de Villa Cándida con `SAVEPOINT` al eliminar; consulta GeoJSON por `bbox` con detección de truncado (`limit + 1`); upsert idempotente de marcadores y edición administrativa auditada; subida privada multipart (máx. 15 MB) con redimensionado JPEG (`2048px`), miniatura (`320px`) y eliminación de EXIF; soporte completo de finalización en modalidades `survey_only`, `map_only` y `both`.
- **Frontend (`apps/web/`)**: ruta `/mapa` con carga diferida de `maplibre-gl`, clustering GeoJSON, alternancia accesible Mapa/Lista, captura GPS/manual/ajuste mediante retícula central, gestión de categorías para admin, fotografías privadas con miniaturas y subida real en preguntas tipo `file` (ítem 17) de encuestas.

### Fases 0–2 — Endurecimiento F1 y Encuestas versionadas (2026-12-03)
- **Endurecimiento F1**: soporte `PGHOST`/`PGPORT`/`PGUSER`/`PGPASSWORD`/`PGDATABASE` en `compose.yaml` y `db.rs` para tolerar caracteres especiales en contraseñas; rate limiter de login por IP y por cuenta con tope de memoria; guarda CSRF estricta con `COOKIE_SECURE=true` y rechazo de `Referer` inválido; `pg_advisory_xact_lock` en bootstrap y protección de último admin; `SAVEPOINT` en `DELETE /users/{id}` para desactivar automáticamente ante cualquier FK; respaldo offline `/index.html` en `sw.js`; limpieza automática de sesión ante `401`; confirmaciones antes de acciones destructivas; migración de `lucide-svelte` a `@lucide/svelte`.
- **Migración `0002_surveys.sql`**: tablas `forms`, `form_versions`, `submissions`, `respondent_data` y `survey_responses` con FKs compuestas `(id, project_id)` para aislamiento multiproyecto.
- **Backend F2 (`forms.rs`, `submissions.rs`)**: esquema tipado con 9 tipos de pregunta y condicionales declarativas, plantilla editable de referencia Villa Cándida (6 secciones, 17 ítems, 11 obligatorios, ítem 17 `file` opcional provisional), publicación inmutable (`409`), upsert idempotente por UUID cliente con control de revisión optimista (`409 revision_conflict`), validación en servidor contra la versión fijada al finalizar y corrección administrativa con motivo obligatorio y auditoría.
- **Frontend F2 (`apps/web/`)**: almacén local en IndexedDB (`dexie`) por usuario y proyecto con reintento automático en `online`/foco, ruta `/encuestas` (relevamientos + constructor visual y versionado para admin) y ruta `/encuestas/relevamiento` (modalidad anónima/voluntaria, stepper por secciones, resumen y corrección administrativa).

### Fases 0 y 1 — Base técnica y esqueleto funcional (2026-12-02)
- Infraestructura reproducible con Docker Compose (`postgis/postgis:17-3.5`, `territorio-api`, `caddy:2.9-alpine`), Dockerfiles multi-stage, `.env.example`, `.gitignore`, `.dockerignore` y proxy mismo origen `/api/v1`.
- Migración inicial `migrations/0001_initial_schema.sql` con PostGIS, UUID, timestamps UTC, restricciones e índices para `users`, `sessions`, `projects`, `project_members` y `audit_events`.
- Backend Rust/Axum (`backend/`) con endpoints `/api/v1/health`, `/api/v1/ready`, autenticación (`/auth/login`, `/auth/logout`, `/auth/me`) con Argon2id, sesiones opacas SHA-256 revocables, guarda CSRF/Origin, límite de intentos de login y comando idempotente `bootstrap-admin`.
- CRUD de cuentas exclusivo para administradores (`/api/v1/users`) con protección del último admin activo, revocación de sesiones al desactivar o restablecer contraseña y desactivación automática cuando existen referencias.
- Gestión multiproyecto (`/api/v1/projects`) con CRUD, archivo preservando datos, clonación de configuración básica sin miembros ni respuestas, membresías y aislamiento estricto por proyecto para facilitadores.
- Frontend PWA SPA en SvelteKit + Svelte 5 + TypeScript + Tailwind CSS v4 (`apps/web/`) con diseño responsive (320 px a escritorio), navegación inferior móvil, barra lateral en escritorio, objetivos táctiles de 44 px, manifest PWA, iconos locales y service worker conservador (sin cachear `/api/`).
- Documentación actualizada (`README.md`, `docs/PROGRESS.md`).

### Planificación inicial
- Especificación preliminar, casos de uso, diagramas y reglas de implementación.
