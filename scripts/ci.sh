#!/usr/bin/env bash
# Local/CI pipeline entrypoint.
#
# Full (default): fmt check, cargo check, clippy, lib/integration tests,
#                 admin install (when needed), nav contract check, admin build.
# Fast:           fmt check (unless --no-fmt), cargo check, admin nav check/build.
# E2E (optional): requires E2E_BASE_URL and a running server; runs the security suite.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT_DIR"

MODE="full"
RUN_FMT=1
RUN_E2E=0
MODE_EXPLICIT=""
CURRENT_STAGE=""

usage() {
    cat <<'EOF'
Usage: bash scripts/ci.sh [options]

Modes:
  --full           Full pipeline (default): fmt, check, clippy, tests, admin build.
  --fast           Quick pipeline: fmt, check, admin nav check/build.

Options:
  --no-fmt         Skip `cargo fmt --all -- --check` (for temporary pre-merge runs).
  --with-e2e       Run tests/e2e/security_e2e.ts --verify after other stages.
                   Requires E2E_BASE_URL (e.g. http://127.0.0.1:18080).
  -h, --help       Show this help.

Exit status is non-zero as soon as a stage fails.
EOF
}

stage() {
    CURRENT_STAGE="$1"
    printf '\n==> %s\n' "$1"
}

trap 'code=$?; if [ "$code" -ne 0 ] && [ -n "$CURRENT_STAGE" ]; then printf "\n==> FAILED: %s (exit %s)\n" "$CURRENT_STAGE" "$code"; fi' EXIT

for arg in "$@"; do
    case "$arg" in
        --full|--fast)
            mode="${arg#--}"
            if [ -n "$MODE_EXPLICIT" ] && [ "$MODE_EXPLICIT" != "$mode" ]; then
                echo "error: --full and --fast are mutually exclusive" >&2
                exit 2
            fi
            MODE="$mode"
            MODE_EXPLICIT="$mode"
            ;;
        --no-fmt)
            RUN_FMT=0
            ;;
        --with-e2e)
            RUN_E2E=1
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown argument: $arg" >&2
            usage >&2
            exit 2
            ;;
    esac
done

run_fmt() {
    if [ "$RUN_FMT" -eq 1 ]; then
        stage "cargo fmt --all -- --check"
        cargo fmt --all -- --check
    else
        echo "skip: cargo fmt (--no-fmt)"
    fi
}

run_check() {
    stage "cargo check --all-targets"
    cargo check --all-targets
}

run_admin() {
    if [ ! -d admin/node_modules ]; then
        stage "admin: npm ci"
        (cd admin && npm ci)
    fi
    stage "admin: npm run check:nav"
    (cd admin && npm run check:nav)
    stage "admin: npm run build"
    (cd admin && npm run build)
}

run_e2e() {
    if [ "$RUN_E2E" -ne 1 ]; then
        return 0
    fi
    if [ -z "${E2E_BASE_URL:-}" ]; then
        echo "error: --with-e2e requires E2E_BASE_URL (e.g. http://127.0.0.1:18080)" >&2
        exit 2
    fi
    if ! command -v deno >/dev/null 2>&1; then
        echo "error: --with-e2e requires deno on PATH" >&2
        exit 2
    fi
    stage "e2e: deno run tests/e2e/security_e2e.ts --verify"
    deno run --allow-net --allow-env tests/e2e/security_e2e.ts --verify
}

if [ "$MODE" = "fast" ]; then
    run_fmt
    run_check
    run_admin
else
    run_fmt
    run_check
    stage "cargo clippy --all-targets"
    # Warnings stay non-blocking; compiler/clippy errors fail the stage.
    cargo clippy --all-targets
    stage "cargo test --lib"
    cargo test --lib
    stage "cargo test --test integration"
    cargo test --test integration
    run_admin
fi

run_e2e

stage "done"
echo "CI pipeline passed (mode=$MODE)"
