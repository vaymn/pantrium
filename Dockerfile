# Pantrium image: API + remote MCP + SPA in one binary. PostgreSQL runs in its own container
# (deploy/docker/compose.yaml). Build: docker build --build-arg PANTRIUM_VERSION=$(git describe --tags) .

FROM node:22-bookworm-slim AS frontend
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1-bookworm AS backend
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY migrations migrations
# Shown by /api/health and the account sheet; defaults to the Cargo.toml version.
# An empty value must stay unset (option_env! would embed "").
ARG PANTRIUM_VERSION=""
RUN if [ -n "$PANTRIUM_VERSION" ]; then export PANTRIUM_VERSION; else unset PANTRIUM_VERSION; fi \
 && cargo build --release -p pantrium-server -p pantrium-mcp

FROM debian:bookworm-slim
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends ca-certificates curl tzdata >/dev/null \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --home /opt/pantrium pantrium
COPY --from=backend /src/target/release/pantrium-server /src/target/release/pantrium-mcp /usr/local/bin/
COPY --from=frontend /src/frontend/dist /opt/pantrium/static
ENV PANTRIUM_BIND=0.0.0.0:8080 \
    PANTRIUM_STATIC_DIR=/opt/pantrium/static \
    PANTRIUM_TZ=Europe/Paris \
    PANTRIUM_SECURE_COOKIE=false \
    RUST_LOG=info
USER pantrium
EXPOSE 8080
# The healthcheck assumes the default PANTRIUM_BIND port (8080): change both together.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s \
  CMD curl -fsS http://127.0.0.1:8080/api/health >/dev/null || exit 1
ENTRYPOINT ["pantrium-server"]
