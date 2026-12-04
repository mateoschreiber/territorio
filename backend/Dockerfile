# syntax=docker/dockerfile:1.7

FROM rust:1.100-bookworm AS builder
WORKDIR /app

COPY backend/Cargo.toml backend/Cargo.lock ./backend/
COPY migrations ./migrations
COPY backend/src ./backend/src

WORKDIR /app/backend
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl gdal-bin \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home appuser \
    && mkdir -p /data/uploads \
    && chown -R appuser:appuser /data

WORKDIR /app
COPY --from=builder /app/backend/target/release/territorio-api /usr/local/bin/territorio-api
COPY --from=builder /app/migrations /app/migrations

USER appuser
EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/territorio-api"]
CMD ["serve"]
