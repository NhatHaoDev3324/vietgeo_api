FROM rust:1.100-slim-bookworm AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates gcc libc6-dev \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY docs/api/openapi.yaml ./docs/api/openapi.yaml
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/build/target,sharing=locked \
    cargo build --locked --release --bins \
    && mkdir -p /out \
    && cp target/release/vietgeo_api target/release/catalog_data target/release/migrate_database /out/

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 vietgeo \
    && useradd --uid 10001 --gid 10001 --no-create-home --shell /usr/sbin/nologin vietgeo \
    && mkdir -p /app/logs /exports \
    && chown 10001:10001 /app/logs /exports
WORKDIR /app
COPY --from=builder /out/vietgeo_api /usr/local/bin/vietgeo_api
COPY --from=builder /out/catalog_data /usr/local/bin/catalog_data
COPY --from=builder /out/migrate_database /usr/local/bin/migrate_database
COPY --chmod=755 deploy/docker-entrypoint.sh /usr/local/bin/vietgeo-entrypoint
COPY migrations ./migrations
COPY data/v1 ./data/v1
COPY data/v2 ./data/v2
COPY README.md ./README.md
COPY docs/data-audit.md ./docs/data-audit.md
ENV APP_HOST=0.0.0.0 \
    APP_PORT=3000 \
    LOG_DIRECTORY=/app/logs
USER 10001:10001
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=3s --start-period=15s --retries=3 \
    CMD curl --fail --silent --show-error --max-time 2 "http://127.0.0.1:${APP_PORT}/ready" >/dev/null || exit 1
ENTRYPOINT ["vietgeo-entrypoint"]
CMD ["vietgeo_api"]
