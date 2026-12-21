# One image: the Rust server, with the built web app compiled into its binary.
# Defaults to SQLite in /data, so `docker run` needs nothing else.

FROM node:24-slim AS web
WORKDIR /web
RUN npm install -g pnpm@12.28.0
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

FROM rust:1-slim-bookworm AS server
# utoipa-swagger-ui downloads the Swagger UI bundle with curl at build time.
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /server
# Build dependencies first so source edits don't rebuild them.
COPY server/Cargo.toml server/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src
# The release build embeds ../web/dist (server/src/web.rs): the binary is the whole app.
COPY --from=web /web/dist /web/dist
COPY server/build.rs ./
COPY server/src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

FROM debian:bookworm-slim
# curl is used by Compose healthchecks against /api/healthz.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home rusteck \
    && mkdir /data && chown rusteck /data
COPY --from=server /server/target/release/rusteck-server /usr/local/bin/rusteck-server
USER rusteck
ENV DATABASE_URL=sqlite:///data/rusteck.db?mode=rwc \
    SERVER_ADDR=0.0.0.0:8080 \
    UPLOAD_DIR=/data/uploads \
    RUST_LOG=rusteck_server=info,tower_http=info
VOLUME /data
EXPOSE 8080
CMD ["rusteck-server"]
