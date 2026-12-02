# Roadmap — implementación por fases

Cada fase es una entrega vertical que debe compilar y ejecutarse. No comenzar la siguiente hasta revisión explícita. Los tiempos y alcance final no están comprometidos.

| Fase | Trabajo | Puerta de aceptación |
|---|---|---|
| 0 — Base | Workspace, Cargo/Node lockfiles, SvelteKit SPA, Axum, PostGIS, migraciones iniciales, Dockerfiles multi-stage, Compose, Caddy, env.example, health/readiness, README/AGENTS/LICENSE. | Build y compose levantan; SPA y `/api/v1/health` responden; conexión DB verificada. |
| 1 — Esqueleto funcional | Login/logout, bootstrap admin, cuentas CRUD exclusivo admin, membresías, proyectos CRUD/archivo, clonación de configuración inicialmente vacía, navegación responsive, manifest/icons/SW básico. | Admin crea facilitador y proyecto, asigna acceso; facilitador inicia sesión y ve solo su proyecto; persiste tras reiniciar. |
| 2 — Encuestas | Constructor, secciones, tipos de Villa Cándida, versiones, publicación, relevamiento anónimo/voluntario, borradores locales y servidor, validación, respuestas. | Reproduce 17 ítems (17 provisional), publica versión, guarda y recupera respuesta, admin modifica con auditoría. |
| 3 — Mapa y fotos | MapLibre, fuentes configurables, GPS/manual/ajuste, categorías editables, bbox y clustering, imágenes privadas/miniaturas, múltiples puntos vinculados, modo mapa solo o ambos. | Crea marcadores reales y fotos, ve cambios desde otro dispositivo; filtros, coordenadas verificables. |
| 4 — Gestión y resiliencia | Revisión/finalización, idempotencia, revisiones, retry, estados, clonación completa de configuración, historial, filtros, archivado. | Desconexión breve no pierde borrador; repetición no duplica; conflicto 409 visible; admin corrige; clon sin datos. |
| 5 — Análisis y exportación | Agregaciones SQL, ECharts, filtros, cruces encuesta/mapa, GeoJSON/CSV/XLSX/GPKG, estilos y ZIP con fotos opcional. | Conteos coherentes, porcentajes correctos, GeoPackage abre en QGIS con CRS y relaciones documentadas. |
| 6 — Cierre y producción | Revisar seguridad, privacidad, backups/restauración, pruebas automatizadas y físicas, auditoría licencias, CI/CD si se autoriza, accesibilidad y mediciones de rendimiento. | Validación integral, backup restaurado, Android/iOS/desktop probados, sin defectos críticos; decisión de despliegue de datos reales. |

## Prioridades
La fase inicial no debe crear pantallas falsas de módulos no implementados: mostrar rutas futuras como deshabilitadas o etiquetadas «pendiente». No instalar GDAL, ECharts ni dependencias de exportación antes de necesitarlas. Mantener contratos y migraciones coherentes. Las pruebas de compilación y controles mínimos son obligatorios por fase; suites extensas y pipelines se reservan para cierre. Si una herramienta falta, informar evidencia, no inventar resultados.
