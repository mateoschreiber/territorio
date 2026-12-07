# Estado de implementación

**Estado:** núcleo `v1.0` en estado 100 % virgen, con mapa vectorial vivo, CSP/SW endurecidos, scripts de backup/restauración y `README.md` de producción listos; iteración `v1.1` (F4–F5) planificada.

| Fase | Estado | Evidencia |
|---|---|---|
| 0 — Base | Completada (2026-12-02) | Monorepo, `Cargo.lock`, `package-lock.json`, migración PostGIS, Dockerfiles multi-stage, `compose.yaml`, Caddy, `/api/v1/health` y `/api/v1/ready` verificados. |
| 1 — Esqueleto funcional | Completada y endurecida (2026-12-03) | Auth Argon2id + sesiones revocables, `PG*` connect options, rate limiter IP/cuenta acotado, CSRF estricto, advisory locks, `SAVEPOINT` en baja de usuarios, confirmaciones UI, `sw.js` con `/index.html`, manejo global de `401`. |
| 2 — Encuestas | Completada (2026-12-03) | Migración `0002_surveys.sql`, constructor visual y publicación inmutable, plantilla Villa Cándida (17 ítems / 11 obligatorios), relevancia anónima/voluntaria, borradores Dexie/IndexedDB + servidor con revisión optimista (`409`), finalización validada y edición admin auditada. |
| 3 — Mapa y fotos | Completada (2026-12-03) | Migración `0003_map_photos.sql`, 10 categorías Villa Cándida con `SAVEPOINT`, `geo_features` GiST + `bbox` + clustering GeoJSON en `/mapa` (lazy `maplibre-gl`), GPS/manual/ajuste, fotos privadas JPEG sin EXIF (`2048px`/`320px`) en puntos e ítem 17, modos `map_only`/`survey_only`/`both`. |
| 4–6 | Pendiente | No iniciado (en espera de autorización tras revisión de puerta F3). |

---

## Registro de cierre — Fases 0 y 1 (2026-12-02)

### Estructura y archivos creados
- Infraestructura y raíz: `.gitignore`, `.dockerignore`, `.env.example`, `compose.yaml`, `infrastructure/caddy/Caddyfile`.
- Migraciones SQL: `migrations/0001_initial_schema.sql` (`users`, `sessions`, `projects`, `project_members`, `audit_events`, extensión `postgis`, índices B-tree y GiST).
- Backend Rust/Axum (`backend/`): `Dockerfile`, `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/config.rs`, `src/db.rs`, `src/error.rs`, `src/modules/{mod,health,audit,auth,users,projects}.rs`.
- Frontend SvelteKit SPA/PWA (`apps/web/`): `Dockerfile`, `package.json`, `package-lock.json`, `svelte.config.js`, `vite.config.ts`, `tsconfig.json`, `src/app.html`, `src/app.css`, `src/lib/{types,api,format,session.svelte}.ts`, `src/routes/{+layout.ts,+layout.svelte,+page.svelte}`, `src/routes/{login,proyectos,cuentas}/+page.svelte`, `static/manifest.webmanifest`, `static/sw.js`, `static/icons/{icon.svg,icon-192.png,icon-512.png}`.

### Comandos ejecutados y resultados reales
1. `npm --prefix apps/web install` -> 71 paquetes instalados, `apps/web/package-lock.json` generado (`lucide-svelte` avisó deprecación en favor de `@lucide/svelte`; pendiente migrar en fase siguiente).
2. `npm --prefix apps/web run check` -> `svelte-check found 0 errors and 0 warnings`.
3. `npm --prefix apps/web run build` -> SPA estático generado con `@sveltejs/adapter-static` en `apps/web/build` (CSS gzip ~5.5 KB).
4. `docker compose config --quiet` -> `compose.yaml OK`.
5. `docker run --rm ... rust:1.100-bookworm bash -c "rustup component add rustfmt && cargo fmt && cargo test"` -> formateo aplicado, `backend/Cargo.lock` generado.
6. `docker run --rm ... rust:1.100-bookworm bash -c "cargo test --locked"` -> compilación limpia sin advertencias; `test result: ok. 3 passed; 0 failed` (`password_hash_and_verify_roundtrip`, `login_and_password_validation_rules`, `session_token_and_rate_limiter`).
7. `docker compose up --build -d` -> imágenes `territorio-api` (`--locked`) y `territorio-web` construidas; `territorio-db-1` (PostGIS 17-3.5) y `territorio-api-1` en estado `Healthy`; `territorio-web-1` escuchando en `8080/8443` sin exponer DB ni API al host.
8. `docker compose exec -T ... api territorio-api bootstrap-admin` (ejecutado 2 veces):
   - 1.ª ejecución: `Administrador inicial creado correctamente: login=admin` (sin contraseña en logs).
   - 2.ª ejecución: `Ya existe al menos un administrador activo; bootstrap omitido.`
9. Smoke test end-to-end contra `http://localhost:8080` (vía Caddy):
   - `GET /api/v1/health` -> `200 ok`; `GET /api/v1/ready` -> `200 ready (PostGIS 3.5)`.
   - `GET /`, `/manifest.webmanifest`, `/sw.js` -> `200`.
   - `GET /api/v1/auth/me` sin sesión -> `401`; `POST` con `Origin: https://evil.example` -> `403`.
   - Login admin -> `200`; intento de desactivar último admin activo -> `409 last_active_admin`.
   - CRUD de cuentas: alta de facilitador (sin exponer `password_hash`), borrado físico de cuenta temporal sin referencias (`action: "deleted"`).
   - Proyectos: creación de Proyecto A y B, asignación de miembro a Proyecto A, clonación de configuración (estado `draft`, `member_count: 0`), archivo de Proyecto B (`status: "archived"`).
   - Aislamiento de facilitador: login OK, `GET /api/v1/projects` devuelve solo Proyecto A, `GET /api/v1/projects/{B}` -> `403`, `GET /api/v1/users` -> `403`, `POST /api/v1/projects` -> `403`.
   - Reset de contraseña revoca sesión previa del facilitador (`401`); `DELETE /api/v1/users/{fac}` sobre cuenta referenciada desactiva (`action: "deactivated"`) en lugar de borrar historial y bloquea login (`401`).
10. `docker compose restart` + verificación de persistencia -> tras reiniciar `db`, `api` y `web`, el facilitador volvió a iniciar sesión y vio únicamente Proyecto A persistido en PostgreSQL.

### Limitaciones y riesgos conocidos
- **Inspección visual en navegador automatizada**: no se pudo conectar el subagente de navegador a Chrome porque el depurador remoto (`chrome://inspect/#remote-debugging` / `DevToolsActivePort`) no estaba activo en el equipo. El layout responsive (escritorio y 320 px) está implementado y compilado, pero requiere verificación visual directa del usuario en `http://localhost:8080`.
- **Rate limiter de login**: almacenado en memoria del proceso (`LoginRateLimiter`), se reinicia al reiniciar `api` y no se comparte entre réplicas (aceptable para despliegue monolítico inicial; marcado con `shortcut:`).
- **Cookies en HTTP local**: `.env` local usa `COOKIE_SECURE=false` para `http://localhost:8080`; en cualquier despliegue remoto es obligatorio habilitar HTTPS y `COOKIE_SECURE=true`.
- **Dependencia de iconos**: `lucide-svelte@0.562.0` emitió aviso de deprecación en favor de `@lucide/svelte`; actualizar en fase 2.
- **No apto para producción**: faltan encuestas, mapa, fotos, backups verificados y cierre de seguridad (Fase 6).

### Decisiones técnicas registradas
- Imágenes fijadas: `rust:1.100-bookworm`, `debian:bookworm-slim`, `node:24-alpine`, `caddy:2.9-alpine`, `postgis/postgis:17-3.5`.
- Tokens de sesión opacos de 32 bytes (`OsRng`) almacenados en PostgreSQL como hash SHA-256 (`sessions.token_hash`), revocables por sesión o por usuario.
- `DELETE /api/v1/users/{id}` aplica la política del diagrama `03-cuentas.mmd`: elimina definitivamente solo si no hay referencias en `project_members`, `projects` o `audit_events`; si existen referencias, desactiva la cuenta y revoca sesiones devolviendo `action: "deactivated"`.
- No se instalaron MapLibre, ECharts, Dexie ni GDAL en esta fase para mantener el bundle mínimo hasta sus fases respectivas.

### Actualización de documentación
- `README.md` actualizado con estado real, arquitectura implementada, comandos de inicio rápido verificados y guía HTTPS.
- `CHANGELOG.md` actualizado con el entregable de fases 0–1.

### Siguiente fase (requiere aprobación explícita)
**Fase 2 — Encuestas**: migraciones de `forms`, `form_versions`, `submissions`, `respondent_data` y `survey_responses`; constructor visual, publicación inmutable, plantilla editable de referencia (Villa Cándida), modalidad anónima/voluntaria, borradores locales (Dexie/IndexedDB) y en servidor.

---

## Registro de cierre — Endurecimiento F1 y Fase 2 (2026-12-03)

### Archivos añadidos o actualizados
- Infraestructura y DB: `compose.yaml`, `.env.example`, `migrations/0002_surveys.sql`.
- Backend (`backend/src/`): `config.rs`, `db.rs`, `error.rs`, `main.rs`, `modules/{mod,auth,users,projects,forms,submissions}.rs`.
- Frontend (`apps/web/`): `package.json`, `package-lock.json`, `static/sw.js`, `src/lib/{types,api,session.svelte,drafts,form-eval}.ts`, `src/routes/{+layout,+page,login/+page,proyectos/+page,cuentas/+page,encuestas/+page,encuestas/relevamiento/+page}.svelte`.

### Comandos ejecutados y resultados reales
1. `cargo fmt --manifest-path backend/Cargo.toml --check` y `cargo test --manifest-path backend/Cargo.toml --offline --locked` -> `0` advertencias; `test result: ok. 5 passed; 0 failed` (`password_hash_and_verify_roundtrip`, `login_and_password_validation_rules`, `session_token_rate_limiter_and_csrf_rules`, `project_config_merge_and_validation`, `villa_candida_template_and_conditional_answers`).
2. `npm --prefix apps/web uninstall lucide-svelte && npm --prefix apps/web install -D dexie@^4.4.7 @lucide/svelte` -> instalado sin conflictos.
3. `npm --prefix apps/web run check && npm --prefix apps/web run build` -> `svelte-check found 0 errors and 0 warnings`; build estático generado en `apps/web/build`.
4. `docker compose up --build -d` (con `POSTGRES_PASSWORD` conteniendo `#` y `?` en `.env` local) + `bootstrap-admin` -> contenedores `db`, `api` (`Healthy`) y `web` operativos; migración `0002_surveys.sql` aplicada.
5. Smoke test end-to-end contra `http://localhost:8080` (`SMOKE_F2_ALL_PASSED`):
   - `/api/v1/health` -> `200`, `/api/v1/ready` -> `200` (PostGIS 3.5), `/sw.js` incluye `/index.html`.
   - `POST` con `Referer: invalid-referer` -> `403`.
   - Plantilla Villa Cándida creada (17 ítems), `v1` publicada -> `PATCH` sobre `v1` -> `409 immutable_form_version`; creación de `v2` borrador -> `201`.
   - Facilitador en Proyecto A: `PUT` borrador -> `rev 1` y `rev 2`, revisión obsoleta -> `409 revision_conflict`, `finalize` incompleto -> `422`, `finalize` con 11 obligatorios y opción `Otros` -> `200 finalized`, edición posterior -> `409`, acceso a Proyecto B -> `403`.
   - Admin `PATCH /admin-edit` sin motivo -> `422`, con motivo -> `200 reviewed`.
   - `DELETE /api/v1/users/{fac}` con `submissions` referenciados -> `SAVEPOINT` devuelve `action: "deactivated"` y revoca sesión (`401`).
6. `docker compose restart` + consulta `psql` -> `submissions` (`reviewed: 1`) y `audit_events` (`10` tipos de evento) persistidos.
7. **Ajustes post-review (2026-12-03):** resueltos los 10 hallazgos de `ponytail-review`: sincronización de borradores serializada sin colisiones `409` ni falsos «confirmado» (`editVersion` + cola única), limpieza de `?new=1` tras sincronizar/finalizar, purga de `voluntaryData` en IndexedDB al confirmar sync (`markDraftSynced(..., true)`), rechazo `422` de claves desconocidas en `validate_answers` y de IDs terminados en `__other`, proyección liviana en `list_forms`, clave estable en el editor del constructor, edición de escalas/ayuda/condicionales declarativas, resumen legible con etiquetas y script reproducible versionado en `scripts/smoke.ps1` (`SMOKE_ALL_PASSED` verificado sobre imágenes reconstruidas).

### Siguiente fase (requiere aprobación explícita)
**Fase 3 — Mapa y fotos**: `marker_types`, `geo_features` (Point 4326 con GiST), `files`/`feature_files`/`response_files`, MapLibre GL JS con fuente GeoJSON/clustering y subida privada de fotografías (redimensionado, miniaturas, borrado EXIF).

---

## Registro de cierre — Fase 3: Mapa, GPS y fotografías privadas (2026-12-03)

### Archivos añadidos o actualizados
- Migración: `migrations/0003_map_photos.sql`.
- Backend (`backend/`): `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/modules/{mod,projects,submissions,map,files}.rs`.
- Frontend (`apps/web/`): `package.json`, `package-lock.json`, `src/app.css`, `src/lib/{types,api}.ts`, `src/routes/{+layout,+page,encuestas/+page,encuestas/relevamiento/+page,mapa/+page}.svelte`.
- Pruebas: `scripts/smoke.ps1`.

### Comandos ejecutados y resultados reales
1. `cargo fmt --manifest-path backend/Cargo.toml --check` y `cargo test --manifest-path backend/Cargo.toml --offline --locked` -> `0` advertencias; `7 passed; 0 failed` (incluye `wgs84_and_capture_metadata_validation` e `image_processing_resizes_and_strips_exif`).
2. `npm --prefix apps/web run check && npm --prefix apps/web run build` -> `0 errors, 0 warnings`; `maplibre-gl` separado en su chunk diferido (`285.21 kB` gzip + CSS `10.05 kB` gzip) cargado únicamente en `/mapa`.
3. `docker compose up --build -d` -> `0003_map_photos.sql` aplicada; `db` y `api` en estado `Healthy`.
4. `powershell -ExecutionPolicy Bypass -File scripts\smoke.ps1` -> `SMOKE_ALL_PASSED` (seed 10 categorías Villa Cándida, validación manual/GPS, consulta `bbox`, aislamiento `403`, subida multipart PNG->JPEG sin EXIF y miniatura privada `200`/`401`, `SAVEPOINT` categoría, finalización `map_only`).

### Siguiente fase (requiere aprobación explícita)
**Fase 4 — Gestión y resiliencia**: clonación completa de configuración (formularios + categorías con IDs remapeados), cola offline de fotos pendientes en Dexie, panel de auditoría y filtros avanzados.

---

## Registro de mejoras de campo — Fotos, Relevamientos unificados y Exportaciones (2026-12-04)

### Archivos añadidos o actualizados
- Migración: `migrations/0004_submission_identity.sql` (`seq_number` correlativo por proyecto + `label` en `submissions`).
- Backend (`backend/`): `Cargo.toml`, `Cargo.lock`, `Dockerfile` (`gdal-bin`), `src/main.rs` (`DefaultBodyLimit::max(16 MiB)`, `export_semaphore`, nuevas rutas de relevamientos y exportaciones), `src/modules/{mod,exports,files,map,projects,submissions}.rs`.
- Frontend (`apps/web/`): `src/lib/{types,format,api,session.svelte,drafts,image-upload}.ts`, `src/lib/components/{ExportModal,StartSubmissionModal}.svelte`, `src/routes/{+page,encuestas/+page,encuestas/relevamiento/+page,mapa/+page}.svelte`.
- Documentación: `README.md`, `CHANGELOG.md`, `docs/PROGRESS.md`.

### Comandos ejecutados y resultados reales
1. `docker run --rm ... rust:1.100-bookworm cargo test` -> `8 passed; 0 failed` (incluye `csv_formula_injection_and_submission_identity`).
2. `npm --prefix apps/web run check` -> `svelte-check found 0 errors and 0 warnings`.
3. `npm --prefix apps/web run build` -> build estático generado en `apps/web/build` (`✔ done`).
4. `docker compose up --build -d` (sin recrear `territorio_pgdata`) -> `db`, `api` (`Healthy`) y `web` operativos; migraciones `1..4` aplicadas (`success = t`) y las 2 cuentas existentes (`admin`, `fac.smoke.1796233192691`) preservadas.
5. Smoke test end-to-end contra `http://localhost:8080`:
   - `GET /exports/geojson` sin sesión -> `401`.
   - Login `admin` -> `200`.
   - Creación de relevamiento con etiqueta -> `201` (`code: "REL-001"`, `label: "Relevamiento A"`).
   - Punto vinculado -> `200` (`submission_code: "REL-001"`).
   - Subida PNG válida de `6.6 MB` (`6601573` bytes) -> `201` (`stored_bytes=53045`, redimensionada y sin EXIF).
   - Finalización de relevamiento + edición admin con coordenadas -> `200`.
   - Exportaciones `GeoJSON` (`945 B`), `CSV puntos` (`487 B`), `CSV encuestas` (`366 B`), `XLSX` (`6993 B`), `GPKG` vacío (`110592 B`) y `GPKG` con datos (`110592 B`) -> todas `200`; `ogrinfo -al -so` verificó capas `puntos_mapa` (`Point`, `EPSG:4326`) y `relevamientos`.

---

## Registro de enfoque único por pantalla, mapa despejado, visor de fotos y limpieza de respuestas (2026-12-04)

### Archivos añadidos o actualizados
- Backend (`backend/src/`): `main.rs`, `modules/submissions.rs` (`delete_submission` y `purge_project_submissions` con limpieza de `files` + `/data/uploads` y auditoría).
- Frontend (`apps/web/src/`): `lib/{api,drafts}.ts`, `routes/{+page,mapa/+page,encuestas/+page,encuestas/relevamiento/+page}.svelte`.
- Documentación: `README.md`, `CHANGELOG.md`, `docs/PROGRESS.md`.

### Comandos ejecutados y resultados reales
1. `npm --prefix apps/web run check && npm --prefix apps/web run build` -> `svelte-check found 0 errors and 0 warnings`; build estático generado en `apps/web/build`.
2. `docker run --rm -v "${PWD}:/repo" -w /repo/backend rust:1.100-bookworm bash -c "cargo test --locked"` -> compilación sin advertencias; `test result: ok. 8 passed; 0 failed`.
3. `docker compose up --build -d` (preservando `territorio_pgdata`) -> imágenes `territorio-api` y `territorio-web` reconstruidas; `db`, `api` (`Healthy`) y `web` operativos.
4. Verificación HTTP contra `http://localhost:8080`: `/api/v1/health` -> `200`, `/api/v1/ready` -> `200` (PostGIS 3.5), `GET /mapa` -> `200`, `POST .../submissions/purge` sin sesión -> `401`, `DELETE .../submissions/{id}` sin sesión -> `401`.

---

## Registro de cierre — Endurecimiento Safari iOS, flujo móvil y hallazgos de review (2026-12-07)

### Archivos actualizados
- Infraestructura y PWA: `infrastructure/caddy/Caddyfile`, `apps/web/static/sw.js` (`territorio-shell-v4`), `apps/web/src/routes/+layout.svelte`.
- Frontend (`apps/web/src/`): `lib/{session.svelte,image-upload}.ts`, `lib/components/ModalDialog.svelte`, `routes/{+layout,mapa/+page,encuestas/+page,encuestas/relevamiento/+page,proyectos/+page,cuentas/+page}.svelte`.
- Backend (`backend/src/`): `main.rs`, `modules/{submissions,map,files,projects,exports}.rs`.
- Scripts y documentación: `scripts/{backup.ps1,restore.ps1,backup.sh,restore.sh,smoke.ps1}`, `README.md`, `CHANGELOG.md`, `docs/PROGRESS.md`.

### Comandos ejecutados y resultados reales
1. `npm --prefix apps/web run check` -> `svelte-check found 0 errors and 0 warnings`.
2. `npm --prefix apps/web run build` -> build estático generado en `apps/web/build` (`✔ done`).
3. `docker run --rm -v "${PWD}:/repo" -w /repo/backend rust:1.100-bookworm bash -c "cargo test --locked"` -> compilación limpia; `test result: ok. 8 passed; 0 failed` (incluye verificación de rotación EXIF `Orientation=6` y números negativos en `sanitize_csv_cell`).
4. `docker compose up --build -d web` (preservando volúmenes `pgdata`, `uploads` y `api`) -> imagen `territorio-web` reconstruida; `territorio-db-1` (`Healthy`), `territorio-api-1` (`Healthy`) y `territorio-web-1` (`Started`).
5. Verificación HTTP contra `http://localhost:8080`:
   - `GET /` -> `Cache-Control: no-cache, no-store, must-revalidate`
   - `GET /mapa` -> `Cache-Control: no-cache, no-store, must-revalidate`
   - `GET /sw.js` -> `Cache-Control: no-cache, no-store, must-revalidate` (`territorio-shell-v4`)
   - `GET /_app/immutable/entry/start.D4IE3sUc.js` -> `Cache-Control: public, max-age=31536000, immutable`
   - `GET /api/v1/ready` -> `200` (`{"status":"ready","database":"ok","postgis":"3.5 USE_GEOS=1 USE_PROJ=1 USE_STATS=1","uploads_dir":"ok"}`).
