# Agent / terminal validation

## P0 — terminal and install

```bash
cargo build --bin skillgarden --features cli
deno run --allow-run --allow-net --allow-env --allow-read --allow-write \
  tests/e2e/cli_e2e.ts
```

Covers login/whoami, list, info, install, idempotent reinstall, SKILL.md
extraction, and a read-less key rejection.

Skill packages created through REST/MCP but missing a Git repository are
materialized from `content` and tagged before `git archive`; missing packages
return `409` instead of an opaque `500`.

## P1 — API key scopes and RBAC

```bash
deno run --allow-net --allow-env tests/e2e/agent_permissions_e2e.ts
```

Matrix: `skills:read`, `skills:write`, empty legacy scopes, revoked/expired
keys, rate limiting, agent identities, cross-tenant private skills, invalid
visibility, and MCP scope enforcement.

## P2 — agent skill lifecycle

```bash
deno run --allow-net --allow-env --allow-read --allow-write --allow-run \
  tests/e2e/agent_skill_flow_e2e.ts
```

Covers create → publish → MCP search/info → install/download → tarball
extraction → install count → MCP evaluation/stats → v2 publish/version lookup → audit surface.

## P3 — install safety and semantics

- CLI extraction rejects absolute paths, `..`, symlinks, hard links, special
  files, oversized archives, and archives without `SKILL.md`.
- Install is atomic via a temp directory and records
  `.skillgarden-install.json`; reinstalling the same name/version is a no-op.
- Unknown visibility values are rejected instead of silently becoming private.
- Download errors are `404` for missing skills and `409` for unpackable
  packages.
