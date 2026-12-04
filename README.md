# Territorio

**Investigación territorial y codiseño participativo, en una sola plataforma.**

PWA privada, mobile-first y autoalojable para que equipos de campo recopilen encuestas, propuestas georreferenciadas y evidencias fotográficas. Diseñada para conectar las voces de la comunidad con análisis y herramientas GIS como QGIS.

`Estado: fases 0–3 implementadas + rediseño UI/UX y mapa en Encarnación verificados localmente · fases 4–6 pendientes · no apto aún para datos reales de producción`

## Capacidades actuales vs. hoja de ruta

| Módulo | Estado real | Alcance |
|---|---|---|
| Base operativa y despliegue | **Implementado (F0)** | Monorepo Rust/Axum + SvelteKit SPA estático, PostgreSQL/PostGIS, Caddy mismo origen, Docker Compose multi-stage, `/api/v1/health` y `/api/v1/ready`. |
| Autenticación y cuentas | **Implementado (F1)** | Login/logout/sesiones opacas revocables (Argon2id, cookies `HttpOnly`), bootstrap único de admin con bloqueo advisory, CRUD de cuentas exclusivo para administradores, protección del último admin y desactivación segura ante referencias (`SAVEPOINT`). |
| Proyectos y membresías | **Implementado (F1)** | CRUD de proyectos independientes, archivo sin pérdida de datos, clonación de configuración básica (sin miembros ni datos) y aislamiento estricto por membresía para facilitadores. |
| Encuestas versionadas | **Implementado (F2)** | Constructor visual por secciones, publicación inmutable, plantilla editable de referencia (Villa Cándida, 17 ítems / 11 obligatorios), modalidad anónima/voluntaria, borradores locales (Dexie/IndexedDB) + sincronización con revisión optimista (`409`), finalización validada en servidor y edición administrativa auditada. |
| Mapa, GPS y fotos | **Implementado (F3 + UI)** | MapLibre GL JS full-bleed centrado por defecto en Encarnación (`-27.3334, -55.8569`), selector de mapa base (Claro OSM/Calles OSM/Satélite), puntos WGS84 con índice GiST + `bbox` + clustering GeoJSON, captura GPS/manual/ajuste conservando fix original, 10 categorías editables Villa Cándida y fotografías privadas sin EXIF con miniaturas (`2048px` / `320px`) y lightbox nativo. |
| Revisión, estadísticas y GIS | Pendiente (F4–F5) | Sincronización tolerante avanzada, clonación completa de formularios/categorías, agregaciones SQL con ECharts y exportación GeoJSON/CSV/XLSX/GeoPackage para QGIS. |

Pensada primero para teléfonos en campo (320 px en adelante) y también para escritorios: navegación inferior móvil, barra lateral en escritorio y objetivos táctiles de 44 px. No requiere cuentas para los vecinos ni suscripciones comerciales de mapas o formularios.

## Arquitectura implementada

```mermaid
flowchart LR
    A["PWA · SvelteKit SPA (estático)"] --> B["Caddy · mismo origen + /api/v1"]
    B --> C["API Rust / Axum"]
    C --> D["PostgreSQL 17 + PostGIS 3.5"]
    C --> E["Volumen privado (/data/uploads)"]
```

- **Backend (`backend/`)**: Rust estable (`territorio-api`), Axum 0.8 (`multipart`), Tokio, SQLx 0.8, Argon2id, `image` (JPEG/PNG/WebP sin EXIF), migraciones SQL versionadas en `migrations/`.
- **Frontend (`apps/web/`)**: SvelteKit + Svelte 5 + TypeScript + `adapter-static` + Tailwind CSS v4 + `@lucide/svelte` + `dexie` (IndexedDB para borradores) + `maplibre-gl` (carga diferida en `/mapa`), manifest PWA, iconos locales y service worker conservador (precachea shell estático sin cachear `/api/`).
- **Infraestructura (`compose.yaml`, `infrastructure/caddy/`)**: imágenes multi-stage sin runtime de Node en producción; PostgreSQL y API sin puertos expuestos al host.

## Inicio rápido (verificado con Docker Compose)

Requisitos: Docker y Docker Compose v2+.

1. **Configurar variables de entorno** (nunca subir `.env` a Git):
   ```bash
   cp .env.example .env
   ```
   Define una contraseña robusta en `POSTGRES_PASSWORD`. En local sobre HTTP (`http://localhost:8080`) mantén `COOKIE_SECURE=false` y `CADDY_SITE_ADDRESS=:80`.

2. **Construir y levantar el stack**:
   ```bash
   docker compose up --build -d
   ```

3. **Verificar salud y disponibilidad**:
   ```bash
   curl http://localhost:8080/api/v1/health
   curl http://localhost:8080/api/v1/ready
   ```

4. **Crear la cuenta administradora inicial (una sola vez)**:
   ```bash
   docker compose exec -T \
     -e BOOTSTRAP_ADMIN_LOGIN=admin \
     -e BOOTSTRAP_ADMIN_PASSWORD="TuClaveSeguraDeMinimo12Caracteres!" \
     -e BOOTSTRAP_ADMIN_NAME="Administración Territorio" \
     api territorio-api bootstrap-admin
   ```
   El comando es idempotente: si ya existe un administrador activo, omite la creación y no registra la contraseña en logs.

5. **Acceder a la aplicación**: abrir `http://localhost:8080` en el navegador e iniciar sesión con la cuenta administradora creada.

### Desarrollo local y HTTPS remoto

- **Frontend local** (con proxy Vite hacia `http://127.0.0.1:3000`):
  ```bash
  npm --prefix apps/web install
  npm --prefix apps/web run check
  npm --prefix apps/web run dev
  ```
- **Backend tests con Docker** (si no hay `cargo` instalado localmente):
  ```bash
  docker run --rm -v "${PWD}:/work" -w /work/backend rust:1.100-bookworm cargo test --locked
  ```
- **Smoke test end-to-end (PowerShell contra `http://localhost:8080`)**:
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts\smoke.ps1 -AdminPassword "TuClaveAdminActual"
  ```
- **HTTPS en acceso remoto / instalación móvil**: para instalar la PWA y usar GPS/cámara fuera de `localhost`, configura un dominio real en `CADDY_SITE_ADDRESS` (ej. `territorio.ejemplo.org`), cambia `COOKIE_SECURE=true` y actualiza `ALLOWED_ORIGINS=https://territorio.ejemplo.org` en `.env`. Caddy gestionará los certificados TLS automáticamente en los puertos 80/443.

## Documentación

| Documento | Contenido |
|---|---|
| [Especificación](docs/SPECIFICATION.md) | Alcance, arquitectura y reglas funcionales |
| [Casos de uso](docs/USE_CASES.md) | Actores, flujos y aceptación |
| [Diagramas](docs/DIAGRAMS.md) | Flujos editables en Mermaid |
| [Encuesta inicial](docs/VILLA_CANDIDA.md) | Preguntas y marcadores de referencia (fase 2) |
| [Roadmap](docs/ROADMAP.md) | Fases y puertas de aceptación |
| [Progreso](docs/PROGRESS.md) | Estado real, evidencia de comandos y limitaciones |
| [Changelog](CHANGELOG.md) | Historial de cambios funcionales |
| [Reglas de agentes](AGENTS.md) | Restricciones de ingeniería |

## Seguridad y alcance actual

La base actual incluye hashing Argon2id, sesiones opacas SHA-256 revocables en PostgreSQL, cookies `HttpOnly`/`SameSite=Lax` (`Secure` configurable para HTTPS), validación CSRF por origen/`Sec-Fetch-Site`, límite de intentos de login en memoria, consultas SQL parametrizadas y control de acceso en servidor por rol y proyecto. **No cargar datos reales de vecinos ni desplegar a producción antes de completar el cierre de seguridad y respaldo (Fase 6).**

## Licencia y atribuciones

Licencia propuesta para el código original: [Apache 2.0](LICENSE), sujeta a confirmación del titular. Ver [avisos de terceros](THIRD_PARTY_NOTICES.md). Los datos de OpenStreetMap y los materiales de investigación tienen condiciones independientes y no quedan relicenciados por este repositorio.
