# Territorio

**Plataforma privada, autoalojable y de código abierto para investigación territorial, relevamiento en campo y codiseño urbano participativo.**

Diseñada con enfoque *mobile-first* para facilitadores en terreno (desde `320 px`) y optimizada para gestión y revisión en escritorio. Permite recopilar encuestas versionadas, propuestas georreferenciadas con GPS o ubicación manual y evidencias fotográficas privadas sin exigir cuentas a los vecinos ni depender de APIs comerciales pagas.

> **Estado actual (`v1.0`):** núcleo operativo completo en estado **100 % virgen** (sin datos de demostración ni plantillas precargadas; proyectos, formularios y categorías se configuran manualmente), con flujo unificado de relevamientos (`REL-00X`), carga fotográfica cámara/galería hasta 15 MB y exportación directa en **Excel (.xlsx)**, **CSV**, **GeoJSON** y **GeoPackage (.gpkg)**. La próxima iteración (`v1.1`) incorporará agregaciones estadísticas SQL con ECharts y cola offline para fotografías.

---

## Principios clave

- **Privacidad y anonimato por defecto:** los vecinos nunca crean cuentas; cada relevamiento es anónimo por defecto y los campos voluntarios se almacenan aislados en una tabla separada (`respondent_data`).
- **Aislamiento estricto por proyecto:** cada proyecto es un espacio independiente respaldado por claves foráneas compuestas `(id, project_id)` en PostgreSQL y verificación de membresía en cada consulta y archivo.
- **Tolerancia a cortes en campo:** los borradores de encuestas se guardan primero en IndexedDB (`Dexie`) y se sincronizan con revisión optimista al servidor sin reclamar guardado remoto hasta recibir confirmación.
- **Cero dependencias comerciales:** compilado en un único binario Rust + SPA estático servido por Caddy, con PostgreSQL/PostGIS propio y cartografía abierta.

---

## Arquitectura y stack tecnológico

```mermaid
flowchart LR
    U["Navegador / PWA (Móvil 320px+ y Escritorio)"] -->|"HTTPS / Mismo origen"| P["Caddy 2.9 (SPA estático + CSP + TLS)"]
    P -->|"/api/v1/*"| A["API Rust / Axum 0.8 (territorio-api)"]
    A -->|"SQLx 0.8 · Pool acotado"| D["PostgreSQL 17 + PostGIS 3.5"]
    A -->|"Imágenes JPEG sin EXIF"| S["Volumen privado (/data/uploads)"]
```

| Capa | Tecnología | Rol en la plataforma |
|---|---|---|
| **Backend** | Rust estable + Axum 0.8 + Tokio + SQLx 0.8 | Binario único modular (`territorio-api`), migraciones SQL, Argon2id, procesamiento de imagen (`image` 0.25), `rust_xlsxwriter` y `ogr2ogr` (GDAL) para GeoPackage. |
| **Base de datos** | PostgreSQL 17 + PostGIS 3.5 | Geometrías `Point` EPSG:4326 con índice GiST, `JSONB` para formularios/respuestas y auditoría inmutable. |
| **Frontend** | SvelteKit + Svelte 5 + TypeScript + Tailwind CSS v4 | SPA estático (`adapter-static`), sin runtime de Node en producción. |
| **Mapa y offline** | MapLibre GL JS + Dexie (IndexedDB) + Service Worker (`v4`) | Carga diferida de mapa vectorial/raster en `/mapa`, borradores locales recuperables y shell SPA sin caché heurística. |
| **Proxy y TLS** | Caddy 2.9 Alpine | Servicio de archivos estáticos (`no-cache` en rutas SPA, `immutable` en `/_app/immutable/*`), cabeceras de seguridad (`CSP`, `X-Frame-Options`), reverse proxy y HTTPS automático. |

---

## Capacidades (`v1.0` vs. hoja de ruta)

| Módulo | Estado | Alcance implementado |
|---|---|---|
| **Cuentas y acceso** | **Operativo (`v1.0`)** | Sesiones opacas `HttpOnly` revocables (SHA-256), Argon2id, límite de intentos por IP y cuenta, guarda CSRF por origen, CRUD exclusivo de administradores, protección del último admin activo y desactivación segura ante referencias. |
| **Proyectos multiproyecto** | **Operativo (`v1.0`)** | Creación, edición, centro de mapa configurable, asignación de facilitadores, duplicación limpia de configuración base y archivo preservando historial. |
| **Encuestas versionadas** | **Operativo (`v1.0`)** | Constructor visual desde cero por secciones, 9 tipos de pregunta y lógica condicional, publicación inmutable, relevamiento identificable (`REL-00X` + nombre opcional), modalidad anónima/voluntaria, visor con miniaturas/lightbox de adjuntos y fotos de mapa, borrado individual, vaciado de respuestas de prueba y corrección administrativa auditada. |
| **Mapa, GPS y fotos** | **Operativo (`v1.0`)** | Mapa full-bleed despejado (>80 % de lienzo libre en móvil) centrado por defecto en Encarnación (`-27.3334, -55.8569`), capas base **Mapa**, **Calles** y **Satélite**, clustering GeoJSON por `bbox`, filtros y categorías en panel desplegable, filtro estricto por relevamiento, captura continua de puntos en móvil/Safari iOS, GPS/manual/ajuste, edición directa de puntos y fotografías privadas con orientación EXIF aplicada y metadatos eliminados (`2048 px` / `320 px`). |
| **Exportación GIS y tablas** | **Operativo (`v1.0`)** | Exportación administrativa bajo demanda (omitiendo `respondent_data` por defecto y neutralizando fórmulas CSV/XLSX) en **GeoJSON**, **CSV** (encuestas y puntos), **Excel (.xlsx)** multi-hoja y **GeoPackage (.gpkg)** `EPSG:4326` para QGIS. |
| **Resiliencia avanzada y estadística** | **Planificado (`v1.1`)** | Cola offline para fotografías, clonación completa de formularios/categorías y agregaciones estadísticas SQL con ECharts. |

---

## Despliegue en producción

**Requisitos:** servidor Linux o Windows con **Docker** y **Docker Compose v2+**, y un dominio apuntando al servidor (`80/tcp` y `443/tcp` abiertos) si se utilizará HTTPS automático con Caddy.

### 1. Configurar variables de entorno

Copia la plantilla y define secretos reales (nunca subas `.env` a Git):

```bash
cp .env.example .env
```

Edita `.env` para producción:

```env
POSTGRES_DB=territorio
POSTGRES_USER=territorio
POSTGRES_PASSWORD=REEMPLAZAR_CON_CLAVE_LARGA_Y_ALEATORIA

COOKIE_SECURE=true
ALLOWED_ORIGINS=https://territorio.tudominio.org
CADDY_SITE_ADDRESS=territorio.tudominio.org
HTTP_PORT=80
HTTPS_PORT=443
```

*(Para pruebas locales en `http://localhost:8080`, mantén `COOKIE_SECURE=false`, `CADDY_SITE_ADDRESS=:80`, `HTTP_PORT=8080` y `ALLOWED_ORIGINS=http://localhost:8080,http://127.0.0.1:8080`).*

### 2. Construir y levantar la pila

```bash
docker compose up --build -d
```

Verifica que la API y PostGIS respondan listos:

```bash
curl -fsS https://territorio.tudominio.org/api/v1/ready
```

### 3. Crear el administrador inicial (una sola vez)

El sistema arranca 100 % vacío. Crea la primera cuenta administradora (contraseña mínima de 12 caracteres):

```bash
docker compose exec -T \
  -e BOOTSTRAP_ADMIN_LOGIN=admin \
  -e BOOTSTRAP_ADMIN_PASSWORD="TuClaveSeguraDeMinimo12Caracteres!" \
  -e BOOTSTRAP_ADMIN_NAME="Administración Territorio" \
  api territorio-api bootstrap-admin
```

> El comando es idempotente: si ya existe un administrador activo, omite la operación y nunca escribe la contraseña en los logs.

### 4. Primeros pasos tras iniciar sesión

1. Ingresa en **Proyectos** y crea tu primer proyecto (modalidad y centro inicial del mapa).
2. En **Encuestas → Constructor**, diseña las secciones y preguntas de tu formulario y publícalo para habilitar relevamientos.
3. En **Mapa → Categorías**, crea las categorías de marcadores que utilizará el equipo en campo.
4. En **Cuentas**, crea las cuentas de tus facilitadores y asígnales acceso desde **Proyectos → Equipo**.

---

## Copias de seguridad y restauración

Antes de cualquier actualización o respaldo periódico, utiliza los scripts incluidos (respaldan de forma consistente la base PostgreSQL/PostGIS y el volumen privado `/data/uploads` con verificación `SHA256SUMS`):

- **Linux / macOS:**
  ```bash
  ./scripts/backup.sh
  ./scripts/restore.sh ./backups/territorio-YYYYMMDD-HHMMSS
  ```
- **Windows (PowerShell):**
  ```powershell
  .\scripts\backup.ps1
  .\scripts\restore.ps1 -BackupDir .\backups\territorio-YYYYMMDD-HHMMSS
  ```

---

## Seguridad implementada

- **Autenticación y sesiones:** contraseñas con **Argon2id**, tokens opacos almacenados como hash **SHA-256** en PostgreSQL, cookies `HttpOnly` + `SameSite=Lax` + `Secure` (en HTTPS) y revocación inmediata al desactivar cuentas o restablecer claves.
- **Protección contra abusos:** limitador de intentos de login por IP y por cuenta en memoria acotada, validación estricta de `Origin`/`Referer` en peticiones mutantes, `Content-Security-Policy`, `X-Frame-Options: DENY` y `X-Content-Type-Options: nosniff` en Caddy.
- **Privacidad de archivos:** límite de 15 MB por subida, verificación de formato real (`JPEG`/`PNG`/`WebP`), recodificación que elimina metadatos **EXIF** (incluidas coordenadas originales de cámara) y entrega únicamente mediante rutas autenticadas por proyecto (`/api/v1/files/{id}`).
- **Aislamiento de red:** ni PostgreSQL ni la API Rust exponen puertos al host; todo el tráfico entra por Caddy.

---

## Desarrollo local y documentación

- **Frontend (con backend corriendo en `:3000`):**
  ```bash
  npm --prefix apps/web install
  npm --prefix apps/web run check
  npm --prefix apps/web run build
  ```
- **Pruebas unitarias de backend y smoke HTTP:**
  ```bash
  cargo fmt --manifest-path backend/Cargo.toml --check
  cargo test --manifest-path backend/Cargo.toml --offline --locked
  ```
  Con la pila levantada en `http://localhost:8080`, puedes ejecutar el smoke test no destructivo (crea y limpia un proyecto temporal):
  ```powershell
  $env:SMOKE_ADMIN_LOGIN="admin"; $env:SMOKE_ADMIN_PASSWORD="..."; .\scripts\smoke.ps1
  ```

Documentación técnica del repositorio:
- [Especificación funcional y técnica](docs/SPECIFICATION.md)
- [Casos de uso](docs/USE_CASES.md)
- [Diagramas de arquitectura](docs/DIAGRAMS.md)
- [Hoja de ruta](docs/ROADMAP.md)
- [Registro de progreso](docs/PROGRESS.md)
- [Historial de cambios](CHANGELOG.md)

---

## Licencia y atribuciones

El código fuente original de **Territorio** se distribuye bajo la licencia [Apache-2.0](LICENSE).

Avisos de terceros y cartografía utilizados en ejecución (respetando sus respectivas licencias y atribuciones visibles en el mapa):
- **MapLibre GL JS** (`BSD-3-Clause`) · **Dexie.js** (`Apache-2.0`) · **Lucide** (`ISC`).
- **Cartografía:** datos de **OpenStreetMap** (`© OpenStreetMap contributors`, ODbL), estilo vectorial **OpenFreeMap Liberty** (`© OpenFreeMap`) e imágenes satelitales **Esri World Imagery** (`© Esri, Maxar, Earthstar Geographics`). Todos los orígenes de mapa son configurables por proyecto para utilizar servidores propios autoalojados.
