# syntax=docker/dockerfile:1.7

FROM node:24-alpine AS builder
WORKDIR /app/apps/web

COPY apps/web/package.json apps/web/package-lock.json* ./
RUN npm ci

COPY apps/web ./
RUN npm run build

FROM caddy:2.9-alpine AS runtime
COPY infrastructure/caddy/Caddyfile /etc/caddy/Caddyfile
COPY --from=builder /app/apps/web/build /srv/web

EXPOSE 80 443
