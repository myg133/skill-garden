# syntax=docker/dockerfile:1.7
#
# SkillGarden 服务端镜像（Rust + Admin SPA）
#
# 构建:
#   docker build -t skillgarden/server:0.3.0 .
# 运行:
#   docker run -p 8080:8080 -v skillgarden-data:/data \
#     -e DATABASE_URL=postgres://... -e SKILLGARDEN_JWT_SECRET=... skillgarden/server:0.3.0
#
# 说明: 服务端二进制固定走 HTTP 传输（src/main.rs），Admin SPA 由服务端托管，
#       因此镜像内必须包含 admin/dist（由下方 admin 阶段构建）。

# ---------- 1. Admin SPA ----------
FROM node:22-bookworm-slim AS admin
WORKDIR /src/admin
COPY admin/package.json admin/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
# 注意: check:nav 需要仓库根的 src/db/migrations 来比对权限种子，
# 而本阶段只 COPY 了 admin/，因此不在镜像构建里跑——它由 .github/workflows/ci.yml 的
# frontend job 在完整检出上执行。
COPY admin/ ./
RUN npm run build

# ---------- 1.5 CLI 分发产物（cli-dist） ----------
# 服务端 GET /api/v1/cli/download/:version/:target 直接读 cli-dist/<version>/<target>/skillgarden[.exe]，
# 没有这个文件 cli.setup 就会返回 "not available for this platform/arch combination"。
# 这里同时构建 Linux（原生）与 Windows（mingw 交叉），两条都需要 mingw 工具链之外的零额外依赖。
FROM rust:1.96-bookworm AS cli

ARG APT_MIRROR=""
ARG CARGO_MIRROR=""

RUN set -eux; \
    if [ -n "$APT_MIRROR" ]; then \
        for f in /etc/apt/sources.list /etc/apt/sources.list.d/debian.sources; do \
            [ -f "$f" ] && sed -i "s|deb.debian.org|$APT_MIRROR|g" "$f" || true; \
        done; \
    fi; \
    apt-get update; \
    apt-get install -y --no-install-recommends -o Acquire::Retries=5 \
        gcc-mingw-w64-x86-64 pkg-config; \
    rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY . .

RUN set -eux; \
    if [ -n "$CARGO_MIRROR" ]; then \
        printf '[source.crates-io]\nreplace-with = "mirror"\n[source.mirror]\nregistry = "%s"\n' "$CARGO_MIRROR" \
            > "${CARGO_HOME:-/usr/local/cargo}/config.toml"; \
    fi; \
    rustup target add x86_64-pc-windows-gnu; \
    cargo build --release --no-default-features --features cli --bin skillgarden \
        --target x86_64-unknown-linux-gnu --target-dir /cli/linux; \
    cargo build --release --no-default-features --features cli --bin skillgarden \
        --target x86_64-pc-windows-gnu --target-dir /cli/windows

# ---------- 2. Rust server ----------
FROM rust:1.96-bookworm AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
# target 与 cargo registry 走 cache mount：镜像层不保留中间产物，但重复构建可复用。
# 二进制在同一个 RUN 里拷出，避免 cache mount 目录不进层导致 COPY --from 失败。
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --bin server \
    && mkdir -p /out \
    && cp target/release/server /out/server

# ---------- 3. Runtime ----------
FROM debian:bookworm-slim AS runtime

# 可选：替换 Debian 源（部分地区直连 deb.debian.org 极慢）。
# 用法: docker build --build-arg APT_MIRROR=mirrors.aliyun.com .
ARG APT_MIRROR=""
RUN set -eux; \
    if [ -n "$APT_MIRROR" ]; then \
        for f in /etc/apt/sources.list /etc/apt/sources.list.d/debian.sources; do \
            [ -f "$f" ] && sed -i "s|deb.debian.org|$APT_MIRROR|g" "$f" || true; \
        done; \
    fi; \
    apt-get update; \
    apt-get install -y --no-install-recommends -o Acquire::Retries=5 \
        ca-certificates curl libssl3 tzdata git; \
    rm -rf /var/lib/apt/lists/*; \
    useradd --system --uid 10001 --create-home --home-dir /app app

WORKDIR /app
COPY --from=builder /out/server ./server
COPY --from=admin /src/admin/dist ./admin/dist

# CLI 分发产物：cli.setup 直接读 cli-dist/<version>/<target>/，缺文件就会报
# "CLI binary vX/target not available for this platform/arch combination"。
# 版本号需与 cli.setup 请求的 version 一致（来自 Cargo.toml / VERSION）。
ARG CLI_VERSION="0.3.0"
COPY --from=cli /cli/linux/x86_64-unknown-linux-gnu/release/skillgarden ./cli-dist/${CLI_VERSION}/linux-x86_64/skillgarden
COPY --from=cli /cli/windows/x86_64-pc-windows-gnu/release/skillgarden.exe ./cli-dist/${CLI_VERSION}/windows-x86_64/skillgarden.exe

RUN mkdir -p /data && chown -R app:app /app /data

USER app

ENV SKILLGARDEN_TRANSPORT=http \
    SKILLGARDEN_HTTP_PORT=8080 \
    SKILLGARDEN_DATA_DIR=/data \
    SKILLGARDEN_ADMIN_DIST=/app/admin/dist \
    RUST_LOG=info

EXPOSE 8080
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=5s --start-period=40s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${SKILLGARDEN_HTTP_PORT}/health" || exit 1

ENTRYPOINT ["./server"]
