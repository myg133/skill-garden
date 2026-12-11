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
# 产物随镜像一起发布，版本号取自仓库根的 VERSION（与 Cargo.toml 校验一致），
# 不在这里写死，避免发版后忘记同步导致 CLI 装不上。
FROM rust:1.96-bookworm AS cli

ARG APT_MIRROR=""
ARG CARGO_MIRROR=""

RUN set -eux; \
    if [ -n "$APT_MIRROR" ]; then \
        for f in /etc/apt/sources.list /etc/apt/sources.list.d/debian.sources; do \
            [ -f "$f" ] && sed -i "s|deb.debian.org|$APT_MIRROR|g" "$f" || true; \
        done; \
    fi; \
    dpkg --add-architecture arm64; \
    apt-get update; \
    apt-get install -y --no-install-recommends -o Acquire::Retries=5 \
        gcc-mingw-w64-x86-64 gcc-aarch64-linux-gnu libc6-dev-arm64-cross \
        libssl-dev:arm64 liblzma-dev:arm64 zlib1g-dev:arm64 libbz2-dev:arm64 \
        pkg-config; \
    rm -rf /var/lib/apt/lists/*

# 国内网络下 rustup 官方源基本不可用，交叉目标几乎拉不下来
ENV RUSTUP_DIST_SERVER=https://rsproxy.cn \
    RUSTUP_UPDATE_ROOT=https://rsproxy.cn/rustup

WORKDIR /src
COPY . .

RUN set -eux; \
    if [ -n "$CARGO_MIRROR" ]; then \
        printf '[source.crates-io]\nreplace-with = "mirror"\n[source.mirror]\nregistry = "%s"\n' "$CARGO_MIRROR" \
            > "${CARGO_HOME:-/usr/local/cargo}/config.toml"; \
    fi; \
    # 版本号取自 VERSION；与 Cargo.toml 不一致时只告警（cli.setup 用的是
    # CARGO_PKG_VERSION，若两者不一致服务端启动会打印 cli-dist 缺失告警）。
    file_version="$(tr -d ' \r\n\t' < VERSION)"; \
    cargo_version="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"; \
    [ "$file_version" = "$cargo_version" ] || \
        echo "WARN: VERSION($file_version) != Cargo.toml($cargo_version)"; \
    rustup target add x86_64-pc-windows-gnu aarch64-unknown-linux-gnu; \
    cargo build --release --no-default-features --features cli --bin skillgarden \
        --target x86_64-unknown-linux-gnu --target-dir /cli/linux; \
    cargo build --release --no-default-features --features cli --bin skillgarden \
        --target x86_64-pc-windows-gnu --target-dir /cli/windows; \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_PATH=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig \
    cargo build --release --no-default-features --features cli --bin skillgarden \
        --target aarch64-unknown-linux-gnu --target-dir /cli/linux-arm64; \
    mkdir -p "/cli/out/${file_version}/linux-x86_64" \
             "/cli/out/${file_version}/linux-aarch64" \
             "/cli/out/${file_version}/windows-x86_64"; \
    cp /cli/linux/x86_64-unknown-linux-gnu/release/skillgarden \
        "/cli/out/${file_version}/linux-x86_64/skillgarden"; \
    cp /cli/linux-arm64/aarch64-unknown-linux-gnu/release/skillgarden \
        "/cli/out/${file_version}/linux-aarch64/skillgarden"; \
    cp /cli/windows/x86_64-pc-windows-gnu/release/skillgarden.exe \
        "/cli/out/${file_version}/windows-x86_64/skillgarden.exe"; \
    find /cli/out -type f -printf '%p %s bytes\n'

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
# 目录结构由 cli 阶段按 VERSION 生成，这里整目录拷入，版本随发版自动对齐。
COPY --from=cli /cli/out ./cli-dist

# macOS 产物无法在 Linux 上交叉链接（native-tls 依赖 Security/CoreFoundation 等 Apple
# 系统框架），需在有 macOS 的机器上构建，产物放在 cli-dist/<target>/skillgarden
# （target 为 macos-aarch64 / macos-x86_64，与 CLI_TARGETS 一致）。
# 存在则合并进镜像的 <version>/<target>/ 下，不存在则跳过。
COPY cli-dist/ /tmp/cli-dist-src/
RUN set -eux; \
    version="$(ls /app/cli-dist | head -n1)"; \
    for target in macos-aarch64 macos-x86_64; do \
        if [ -f "/tmp/cli-dist-src/${target}/skillgarden" ]; then \
            mkdir -p "/app/cli-dist/${version}/${target}"; \
            cp "/tmp/cli-dist-src/${target}/skillgarden" "/app/cli-dist/${version}/${target}/skillgarden"; \
            chmod +x "/app/cli-dist/${version}/${target}/skillgarden"; \
            echo "prebuilt ${target} merged"; \
        fi; \
    done; \
    rm -rf /tmp/cli-dist-src; \
    ls -R /app/cli-dist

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
