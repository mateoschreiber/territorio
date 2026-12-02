# Diagramas de flujos — Territorio

Editables en Mermaid; GitHub renderiza los bloques. Cada archivo `.mmd` está en `diagrams/`. Son modelos de diseño, no implementación validada.

## Arquitectura general

[Fuente editable](diagrams/01-architecture.mmd)

```mermaid
flowchart TD
  M["Móvil / PWA"] --> W["Caddy: SPA + HTTPS"]
  D["Escritorio / web"] --> W
  M <--> L["IndexedDB: borradores y cola"]
  W --> A["Rust / Axum API"]
  A --> P[("PostgreSQL + PostGIS")]
  A --> F["Volumen privado de archivos"]
  A --> X["Exportación GDAL / CSV / XLSX"]
  X --> Q["QGIS"]
  M --> B["Fuente cartográfica configurada"]
  D --> B
  P --> K["Backup externo"]
  F --> K
```

## Relevamiento en campo

[Fuente editable](diagrams/02-relevamiento.mmd)

```mermaid
flowchart TD
  A["Facilitador inicia sesión"] --> B["Selecciona proyecto asignado"]
  B --> C["Nuevo relevamiento: UUID"]
  C --> D{"Modalidad"}
  D -->|Anónima| E["Sin identidad personal"]
  D -->|Voluntaria| F["Datos básicos opcionales"]
  E --> G["Borrador"]
  F --> G
  G --> H{"Módulo elegido"}
  H -->|Encuesta| I["Responder versión publicada"]
  H -->|Mapa| J["Registrar punto y foto opcional"]
  I --> K["Auto-guardado"]
  J --> K
  K --> L{"Agregar otro módulo o punto?"}
  L -->|Sí| H
  L -->|No| N["Revisar y finalizar"]
  N --> O{"Válido y confirmado por servidor?"}
  O -->|No| K
  O -->|Sí| P["Finalizado: disponible para equipo"]
  P --> R["Admin revisa / corrige con motivo"]
```

## CRUD exclusivo de cuentas

[Fuente editable](diagrams/03-cuentas.mmd)

```mermaid
flowchart TD
  A["Solicitud de gestión de cuentas"] --> B{"Sesión válida?"}
  B -->|No| C["401"]
  B -->|Sí| D{"Rol admin?"}
  D -->|No| E["403: no CRUD"]
  D -->|Sí| F{"Operación"}
  F -->|Crear| G["Validar datos y hash"]
  F -->|Consultar| H["Listar / detalle sin hash"]
  F -->|Modificar| I["Validar cambios y permisos"]
  F -->|Desactivar / eliminar| J{"Último admin o referencias?"}
  J -->|Último admin| K["Rechazar"]
  J -->|Referencias| L["Desactivar y revocar sesiones"]
  J -->|Sin referencias y permitido| M["Eliminar según política"]
  G --> N["Persistir y auditar"]
  I --> N
  L --> N
  M --> N
```

## Versionado de encuesta

[Fuente editable](diagrams/04-formulario.mmd)

```mermaid
flowchart TD
  A["Admin crea formulario"] --> B["Borrador: editar preguntas y opciones"]
  B --> C["Validar y previsualizar"]
  C --> D{"Esquema válido?"}
  D -->|No| B
  D -->|Sí| E["Publicar versión inmutable"]
  E --> F["Respuesta fija versión e IDs"]
  E --> G["Admin solicita modificar"]
  G --> H["Copiar a nueva versión borrador"]
  H --> B
  F --> I["Analizar según versión y semántica"]
```

## Sincronización y conflictos

[Fuente editable](diagrams/05-sync.mmd)

```mermaid
flowchart TD
  A["Cambio de formulario o punto"] --> B["Persistir borrador IndexedDB"]
  B --> C{"API disponible?"}
  C -->|No| D["Pendiente: conservar y mostrar"]
  D -->|Foco / online / reintento| C
  C -->|Sí| E["Enviar UUID + idempotencia + revisión"]
  E --> F{"Respuesta"}
  F -->|2xx confirmado| G["Actualizar revisión y limpiar copia confirmada"]
  F -->|409| H["Conservar borrador y resolver conflicto"]
  F -->|401| I["Reautenticar sin perder borrador"]
  F -->|Red / 5xx| D
  F -->|422| J["Mostrar validación y corregir"]
  H --> B
  I --> C
  J --> B
  G --> K["Otros dispositivos refrescan datos"]
```

## Gestión multiproyecto

[Fuente editable](diagrams/06-proyectos.mmd)

```mermaid
flowchart TD
  A["Admin selecciona proyecto"] --> B{"Acción"}
  B -->|Crear| C["Nuevo proyecto vacío"]
  B -->|Duplicar| D["Copiar configuración / formularios / categorías"]
  D --> E["IDs nuevos; remapear relaciones internas"]
  E --> F["Excluir respuestas, fotos, miembros e historial"]
  F --> G["Nuevo proyecto borrador"]
  C --> G
  G --> H["Asignar facilitadores y publicar configuración"]
  H --> I["Activo"]
  B -->|Archivar| J["Conservar historial y exportación"]
```

## Registro geográfico y fotos

[Fuente editable](diagrams/07-mapa.mmd)

```mermaid
flowchart TD
  A["Añadir marcador"] --> B{"Método"}
  B -->|GPS| C["Obtener fix y precisión"]
  C --> D{"Ajustar?"}
  D -->|No| E["Confirmar fix"]
  D -->|Sí| F["Conservar fix original; mover punto"]
  B -->|Manual o GPS denegado| G["Seleccionar ubicación manual"]
  E --> H["Elegir categoría / comentario"]
  F --> H
  G --> H
  H --> I["Adjuntar fotografía si corresponde"]
  I --> J["Validar coordenadas y área"]
  J --> K["Guardar Point 4326 + método + precisión según origen"]
  K --> L["PostGIS: bbox, filtro, clustering en mapa"]
```

## Análisis y exportación

[Fuente editable](diagrams/08-analysis-export.mmd)

```mermaid
flowchart TD
  A["Seleccionar proyecto y filtros"] --> B["Aplicar ACL y estado finalizado/revisado"]
  B --> C["Agregaciones SQL / PostGIS"]
  C --> D["Indicadores y ECharts"]
  C --> E["Distribución espacial"]
  B --> F["Exportación autorizada"]
  F --> G["Excluir identidad voluntaria por defecto"]
  G --> H["GeoJSON / CSV / XLSX / GPKG vía GDAL"]
  H --> I["ZIP opcional: fotos, IDs, diccionario, estilos"]
  I --> J["Descarga privada / QGIS"]
```

## Modelo relacional conceptual

[Fuente editable](diagrams/09-data-model.mmd)

```mermaid
erDiagram
  USERS ||--o{ PROJECT_MEMBERS : assigned
  PROJECTS ||--o{ PROJECT_MEMBERS : includes
  PROJECTS ||--o{ FORMS : owns
  FORMS ||--o{ FORM_VERSIONS : versions
  PROJECTS ||--o{ MARKER_TYPES : configures
  PROJECTS ||--o{ SUBMISSIONS : collects
  USERS ||--o{ SUBMISSIONS : facilitates
  SUBMISSIONS ||--o| RESPONDENT_DATA : optional
  SUBMISSIONS ||--o{ SURVEY_RESPONSES : contains
  FORM_VERSIONS ||--o{ SURVEY_RESPONSES : pins
  SUBMISSIONS ||--o{ GEO_FEATURES : contains
  MARKER_TYPES ||--o{ GEO_FEATURES : classifies
  GEO_FEATURES ||--o{ FEATURE_FILES : links
  FILES ||--o{ FEATURE_FILES : stored
  SURVEY_RESPONSES ||--o{ RESPONSE_FILES : links
  FILES ||--o{ RESPONSE_FILES : stored
  SUBMISSIONS ||--o{ AUDIT_EVENTS : records
```

## Vistas SVG

Previsualizaciones vectoriales generadas desde los flujos; las fuentes `.mmd` son la referencia editable.

- [01-architecture](diagrams/01-architecture.svg)
- [02-relevamiento](diagrams/02-relevamiento.svg)
- [03-cuentas](diagrams/03-cuentas.svg)
- [04-formulario](diagrams/04-formulario.svg)
- [05-sync](diagrams/05-sync.svg)
- [06-proyectos](diagrams/06-proyectos.svg)
- [07-mapa](diagrams/07-mapa.svg)
- [08-analysis-export](diagrams/08-analysis-export.svg)
- [09-data-model](diagrams/09-data-model.svg)
