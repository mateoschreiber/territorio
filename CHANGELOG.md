# Changelog

## Unreleased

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
