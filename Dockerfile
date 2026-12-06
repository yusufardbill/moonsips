# syntax=docker/dockerfile:1
# MoonSips — image untuk Dokploy (ADR-018).
# Stage 1 compile binary Rust; stage 2 hanya berisi binary + file statis.
# Template askama dan migrasi sqlx sudah ter-embed di dalam binary.

# ---------- Stage 1: build ----------
FROM rust:1.85-slim-bookworm AS build
WORKDIR /src

# Cache dependency: compile crate pihak ketiga dulu dengan main.rs kosong,
# supaya perubahan kode aplikasi tidak memicu compile ulang semua dependency.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src target/release/moonsips* target/release/deps/*moonsips* target/release/.fingerprint/moonsips-*

COPY src ./src
COPY templates ./templates
COPY migrations ./migrations
RUN cargo build --release --locked

# ---------- Stage 2: runtime ----------
FROM debian:bookworm-slim
# sqlite3: untuk backup (`sqlite3 ... ".backup ..."`); curl: healthcheck.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates sqlite3 curl \
    && rm -rf /var/lib/apt/lists/*

# Jalan sebagai user biasa, bukan root.
RUN useradd --system --uid 10001 --home-dir /app moonsips \
    && mkdir -p /app /data/uploads \
    && chown -R moonsips:moonsips /data

WORKDIR /app
COPY --from=build /src/target/release/moonsips /app/moonsips
COPY static /app/static

# Default untuk container. Rahasia (ADMIN_PASSWORD_HASH) dan BASE_URL diisi di Dokploy.
ENV BIND_ADDR=0.0.0.0:3000 \
    DATABASE_URL=sqlite:///data/moonsips.db \
    UPLOAD_DIR=/data/uploads \
    STATIC_DIR=/app/static \
    RUST_LOG=moonsips=info,tower_http=info

# /data WAJIB di-mount sebagai volume persisten (database + gambar QRIS).
VOLUME ["/data"]
USER moonsips
EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:3000/healthz || exit 1

CMD ["/app/moonsips"]
