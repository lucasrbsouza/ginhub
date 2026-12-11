# syntax=docker/dockerfile:1.7
#
# GinHub image: the Svelte frontend is built with Node, the server with Rust,
# and both are copied into a small Debian runtime that only adds git (used
# for reading repositories, never for running their scripts), CA
# certificates and tini.

# ---------------------------------------------------------------- frontend
FROM node:22-bookworm-slim AS web
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
RUN npm run build

# ------------------------------------------------------------------ server
FROM rust:1-bookworm AS server
WORKDIR /src/backend
# Build the dependencies first so source changes do not rebuild them.
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src \
    && echo 'fn main() {}' > src/main.rs \
    && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src
COPY backend/ ./
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

# ----------------------------------------------------------------- runtime
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates git tini \
    && rm -rf /var/lib/apt/lists/*

COPY --from=server /src/backend/target/release/ginhub /usr/local/bin/ginhub
COPY --from=web /src/frontend/dist /app/web

ENV GINHUB_BIND=0.0.0.0:8484 \
    GINHUB_IN_CONTAINER=1 \
    GINHUB_DATA_DIR=/data \
    GINHUB_STATIC_DIR=/app/web \
    HOME=/tmp

# docker-compose.yml overrides the user with your own UID/GID, so files
# GinHub writes in your tool folders keep your ownership.
USER 1000:1000
EXPOSE 8484
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=10s --start-period=20s --retries=3 \
    CMD ["/usr/local/bin/ginhub", "healthcheck"]

ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/ginhub"]
