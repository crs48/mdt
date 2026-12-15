FROM node:24-bookworm-slim@sha256:873f586f3794f52281bd039bf02c048a0be08fde619338f9941bad1eb6b34530 AS web
WORKDIR /src
RUN npm install --global pnpm@10.34.5
COPY package.json pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY apps ./apps
COPY tsconfig.json vite.config.ts vite.web.config.ts ./
RUN pnpm build:web

FROM rust:1.97.1-bookworm@sha256:0e2bcaef56d041a486784e54104a81aebe0da44bd03019bd70bc0401e42e4a97 AS rust
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends libdbus-1-dev libssl-dev pkg-config && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY algorithms/morning.edn ./algorithms/morning.edn
COPY vendor ./vendor
COPY apps/desktop/src-tauri ./apps/desktop/src-tauri
RUN cargo build --locked --release -p mdt-tracker --features server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libdbus-1-3 libssl3 gosu curl && rm -rf /var/lib/apt/lists/* && useradd --system --uid 10001 mdt
COPY --from=rust /src/target/release/mdt-tracker /usr/local/bin/mdt-tracker
COPY --from=web /src/dist-web /app/web
COPY deploy/certs/rds-global-bundle.pem /app/rds-global-bundle.pem
COPY deploy/railway/*.toml /app/config/
COPY scripts/tracker-entrypoint.sh /usr/local/bin/tracker-entrypoint
ENV HOST=0.0.0.0 PORT=8787 MDT_TRACKER_DATA=/data/mdt MDT_WEB_DIR=/app/web
EXPOSE 8787
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s CMD curl --fail --silent http://localhost:${PORT}/ready || exit 1
ENTRYPOINT ["tracker-entrypoint"]
