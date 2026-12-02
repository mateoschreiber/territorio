# Changelog

## Unreleased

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
