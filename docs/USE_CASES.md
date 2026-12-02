# Casos de uso y aceptación funcional

Actores: A = administrador, F = facilitador, V = vecino (interlocutor sin cuenta). Todo acceso de F limitado a proyectos asignados. Los casos son requisitos, no pruebas ejecutadas.

| ID | Actor | Precondición y flujo principal | Alternativa / aceptación |
|---|---|---|---|
| UC01 | A/F | Cuenta activa: login, servidor crea sesión, abre inicio. | Credenciales inválidas sin revelar existencia de cuenta; cuenta desactivada no entra. |
| UC02 | A | Crear, consultar/listar, editar, resetear, desactivar/eliminar cuenta, asignar rol/membresía. | F recibe 403 aunque llame API; último admin protegido; historial intacto, sesiones revocadas al desactivar. |
| UC03 | A | Crear proyecto, definir área y miembros, activar o archivar. | F no crea proyecto ni ve otro; archivo conserva datos. |
| UC04 | A | Duplicar configuración de proyecto existente. | Nuevo ID, formularios/categorías remapeados, cero respuestas/fotos/miembros/historial copiados. |
| UC05 | A | Crear formulario, editar secciones/preguntas/opciones, previsualizar, publicar. | Validar IDs únicos, opciones y tipos; publicación inmutable. |
| UC06 | A | Editar formulario publicado creando versión nueva. | Respuestas previas conservan versión, semántica y opciones; borrador anterior sigue válido según versión fijada. |
| UC07 | A | Crear/editar/desactivar categoría con color, icono y reglas. | Categorías históricas consultables; impedir borrado que rompa referencias. |
| UC08 | F/V | Elegir proyecto, iniciar nuevo relevamiento, elegir anónimo o voluntario. | No exigir nombre/CI; ID automático; cambiar modalidad antes de enviar con confirmación si borra datos. |
| UC09 | F/V | Completar encuesta por secciones, guardar borrador. | Validación de requeridos al finalizar; recuperar tras cerrar navegador; sin datos de otro usuario. |
| UC10 | F/V | GPS actual, punto manual o ajustar GPS, seleccionar tipo y comentar. | Permiso GPS denegado: manual; precisión original no se atribuye al punto corregido; confirmar coordenadas. |
| UC11 | F/V | Capturar/adjuntar foto a marcador o respuesta. | Reintento si falla, tamaño/tipo inválido rechazado, foto privada y relacionada; no marcar subida sin ACK. |
| UC12 | F | Añadir varios puntos, alternar mapa/encuesta, revisar y finalizar. | Mapa solo o encuesta sola según regla propuesta; validar al menos un módulo; no finalizar si falta obligatorio. |
| UC13 | F | Se interrumpe Internet; autosave local, reintentar al volver, confirmar. | Estado local/pendiente visible; mismo UUID/idempotency no duplica; 409 preserva borrador. |
| UC14 | A/F | Segundo dispositivo abre proyecto, lista registros confirmados. | Sincronización al refrescar/foco; no mostrar datos pendientes de otro equipo como confirmados. |
| UC15 | A | Revisar/corregir registro finalizado con motivo. | Auditoría de actor/fecha/cambio; F no puede cambiarlo; versión de formulario se conserva. |
| UC16 | A/F autorizado | Filtrar registros, estadísticas por pregunta/categoría/fecha. | Separar conteo encuestas, puntos y relevamientos; porcentajes con denominador válido; versionado correcto. |
| UC17 | A | Exportar proyecto GeoJSON/CSV/XLSX/GPKG y fotos opcionales. | QGIS abre GPKG válido, IDs conservados, exportación predeterminada sin identidad voluntaria; ACL en descarga. |
| UC18 | A | Archivar proyecto y recuperar registros históricos. | No mezcla datos ni habilita nuevos relevamientos por defecto; exportación autorizada sigue disponible. |
| UC19 | A/F | Instalar PWA desde navegador compatible o usar web. | HTTPS/GPS/cámara según permisos; escritorio y móvil funcionales; instalación no obligatoria. |

## Escenario vertical de validación
Admin crea proyecto de prueba, facilitador y permisos; publica plantilla autorizada y diez categorías. Facilitador A registra encuesta anónima y tres puntos (parque infantil, gym, baño), adjunta foto. Facilitador B registra otro relevamiento, comprueba los confirmados. Admin corrige un comentario con motivo; crea nueva versión de formulario sin alterar la antigua, clona proyecto sin datos, consulta estadísticas y exporta a QGIS. Usar datos sintéticos exclusivamente. Finalizar cada fase con parte del recorrido ejecutada y evidencias reales.
