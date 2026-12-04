#!/usr/bin/env -S deno run --allow-net --allow-env
/**
 * SkillGarden security E2E for REQ-005 / REQ-006 / REQ-007 / REQ-008 / REQ-010.
 *
 * Usage (server must already be running, from repo root):
 *   deno run --allow-net --allow-env tests/e2e/security_e2e.ts --verify
 *   deno run --allow-net --allow-env tests/e2e/security_e2e.ts --baseline
 *
 * Options:
 *   --verify            Assert post-fix behavior; exit 1 on any FAIL. (default)
 *   --baseline          Run the same cases against unpatched develop; failures
 *                       are reported as KNOWN-FAIL and do not change exit code.
 *   --base-url <url>    Server base URL. Default: $E2E_BASE_URL or
 *                       http://127.0.0.1:18080
 *   --verbose           Print response bodies for every case.
 *   --help
 *
 * Environment:
 *   E2E_BASE_URL        Same as --base-url.
 *
 * Notes:
 *   - Every run registers fresh users/orgs/skills with a unique nonce, so it
 *     can be repeated against the same database/server.
 *   - REQ-006 acceptance text says "/admin/system-roles", but the actual
 *     router route in this codebase is "/admin/system-role-assignments"
 *     (POST/DELETE). This script uses the real route.
 *   - REQ-005 rate limiting shares login_rate_limiter (5 requests / 300s).
 *     This script uses a fresh email per run, so it is repeatable.
 */

type Mode = "baseline" | "verify";

interface HttpResult {
  status: number;
  text: string;
  json: unknown;
}

interface UserCtx {
  username: string;
  password: string;
  email: string;
  token: string;
  id: string;
  tenantId: string;
  tenantRole: string;
}

interface OrgCtx {
  id: string;
  slug: string;
  name: string;
}

interface CaseResult {
  id: string;
  desc: string;
  expected: string;
  pass: boolean;
  actual: string;
}

interface McpOutcome {
  http: number;
  ok: boolean;
  error: string;
  data: Record<string, unknown>;
  raw: string;
}

let mode: Mode = "verify";
let baseUrl = Deno.env.get("E2E_BASE_URL") ?? "http://127.0.0.1:18080";
let verbose = false;

const args = [...Deno.args];
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  switch (a) {
    case "--verify":
      mode = "verify";
      break;
    case "--baseline":
      mode = "baseline";
      break;
    case "--base-url":
      baseUrl = args[++i];
      break;
    case "--verbose":
      verbose = true;
      break;
    case "--help":
    case "-h":
      console.log(
        "usage: deno run --allow-net --allow-env tests/e2e/security_e2e.ts " +
          "[--verify|--baseline] [--base-url URL] [--verbose]",
      );
      Deno.exit(0);
      break;
    default:
      console.error(`unknown argument: ${a}`);
      Deno.exit(2);
  }
}
baseUrl = baseUrl.replace(/\/+$/, "");

const results: CaseResult[] = [];
const nonce = `${Date.now().toString(36)}${
  Math.random().toString(36).slice(2, 6)
}`;
const password = `E2ePass!${nonce}`;

// REQ-010 permission fixtures and REQ-008 MCP sessions need the on-disk data
// directory (git repos). Default to the RUNBOOK location relative to this file.
const dataDir = Deno.env.get("E2E_DATA_DIR") ??
  (() => {
    let p = decodeURIComponent(
      new URL("../../../.aw/tmp/e2e/data", import.meta.url).pathname,
    );
    if (/^\/[A-Za-z]:/.test(p)) p = p.slice(1);
    return p;
  })();
const jwtSecret = Deno.env.get("SKILLGARDEN_JWT_SECRET") ??
  "e2e-fixed-secret-do-not-use-in-prod";

// Shared cross-tenant fixtures created by REQ-008 and reused by REQ-010.
let bToolId = "";
let bGroupId = "";
let bOrgApiKey = "";
let bSessionId = "";

function bodySnippet(value: unknown): string {
  const text = typeof value === "string" ? value : JSON.stringify(value);
  if (!text) return "<empty>";
  return text.length > 300 ? `${text.slice(0, 300)}…` : text;
}

function record(
  id: string,
  desc: string,
  expected: string,
  pass: boolean,
  actual: string,
): void {
  const result: CaseResult = { id, desc, expected, pass, actual };
  results.push(result);
  const tag = pass ? "PASS" : mode === "baseline" ? "KNOWN-FAIL" : "FAIL";
  console.log(`[${tag}] ${id} ${desc}`);
  console.log(`         expected: ${expected}`);
  console.log(`         actual  : ${actual}`);
}

function recordStatus(
  id: string,
  desc: string,
  expected: string,
  expectedStatus: number | number[],
  res: HttpResult,
): void {
  const ok = Array.isArray(expectedStatus)
    ? expectedStatus.includes(res.status)
    : res.status === expectedStatus;
  const actual = res.status.toString() +
    (verbose ? ` body=${bodySnippet(res.json ?? res.text)}` : "");
  record(id, desc, expected, ok, actual);
}

async function request(
  method: string,
  path: string,
  opts: {
    token?: string;
    body?: unknown;
    timeoutMs?: number;
  } = {},
): Promise<HttpResult> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), opts.timeoutMs ?? 15000);
  try {
    const headers: Record<string, string> = { accept: "application/json" };
    if (opts.token) headers.authorization = `Bearer ${opts.token}`;
    if (opts.body !== undefined) headers["content-type"] = "application/json";
    const res = await fetch(`${baseUrl}${path}`, {
      method,
      headers,
      body: opts.body === undefined ? undefined : JSON.stringify(opts.body),
      signal: controller.signal,
    });
    const text = await res.text();
    let json: unknown = undefined;
    try {
      json = JSON.parse(text);
    } catch {
      // non-JSON (e.g. upstream error page); keep text for reporting.
    }
    return { status: res.status, text, json };
  } finally {
    clearTimeout(timer);
  }
}

function asRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

function parseUser(
  label: string,
  res: HttpResult,
): { token: string; id: string; tenantId: string; tenantRole: string } {
  if (res.status !== 200 && res.status !== 201) {
    throw new Error(
      `${label} failed (status ${res.status}): ${bodySnippet(res.text)}`,
    );
  }
  const root = asRecord(res.json);
  const user = asRecord(root.user);
  const token = typeof root.token === "string" ? root.token : "";
  const id = typeof user.id === "string" ? user.id : "";
  const tenantRoles = Array.isArray(user.tenant_roles) ? user.tenant_roles : [];
  const firstTenant = asRecord(tenantRoles[0]);
  const tenantId = typeof firstTenant.tenant_id === "string"
    ? firstTenant.tenant_id
    : "";
  const tenantRole = typeof firstTenant.role_name === "string"
    ? firstTenant.role_name
    : "";
  if (!token || !id) {
    throw new Error(
      `${label} response missing token/user.id: ${bodySnippet(res.text)}`,
    );
  }
  return { token, id, tenantId, tenantRole };
}

async function registerAndLogin(label: "A" | "B"): Promise<UserCtx> {
  const username = `e2e${label.toLowerCase()}_${nonce}`;
  const email = `${username}@e2e.local`;
  const tenantName = `E2ETenant${label}-${nonce}`;

  const reg = await request("POST", "/api/v1/auth/register", {
    body: {
      username,
      display_name: `E2E User ${label}`,
      email,
      password,
      tenant_name: tenantName,
    },
  });
  const regUser = parseUser(`register(${label})`, reg);

  const login = await request("POST", "/api/v1/auth/login", {
    body: { username, password },
  });
  const loginUser = parseUser(`login(${label})`, login);

  if (
    loginUser.tenantId && regUser.tenantId &&
    loginUser.tenantId !== regUser.tenantId
  ) {
    console.warn(
      `WARN: ${label} registration tenant ${regUser.tenantId} != login tenant ${loginUser.tenantId}`,
    );
  }

  record(
    `R6-000-${label}`,
    `SaaS registration/login creates tenant for user ${label}`,
    "2xx register + 200 login; tenant_roles contains tenant_admin with tenant_id",
    reg.status >= 200 && reg.status < 300 &&
      login.status === 200 &&
      loginUser.tenantRole === "tenant_admin" &&
      loginUser.tenantId !== "",
    `register=${reg.status}, login=${login.status}, role=${
      loginUser.tenantRole || "<none>"
    }, tenant=${loginUser.tenantId || "<none>"}`,
  );

  return {
    username,
    password,
    email,
    token: loginUser.token,
    id: loginUser.id,
    tenantId: loginUser.tenantId,
    tenantRole: loginUser.tenantRole,
  };
}

async function ensureOrg(
  token: string,
  userEmail: string,
  slug: string,
  name: string,
  tenantId: string,
): Promise<OrgCtx> {
  const created = await request("POST", "/api/v1/organizations", {
    token,
    body: {
      name,
      slug,
      display_name: name,
      description: `E2E ${name}`,
      tenant_id: tenantId,
    },
  });
  if (created.status !== 201) {
    throw new Error(
      `create org ${slug} failed (status ${created.status}): ${
        bodySnippet(created.text)
      }`,
    );
  }
  const org = asRecord(created.json);
  const id = typeof org.id === "string" ? org.id : "";
  const realSlug = typeof org.slug === "string" ? org.slug : slug;
  if (!id) {
    throw new Error(
      `create org ${slug} missing id: ${bodySnippet(created.text)}`,
    );
  }

  // create_org does not add the creator as a member; tenant_admin can invite
  // members of their own tenant (require_org_member tenant bypass). Self-invite
  // as admin so the org-skill endpoint (which checks raw membership) works.
  const invite = await request("POST", `/api/v1/orgs/${realSlug}/members`, {
    token,
    body: { email: userEmail, role: "admin" },
  });
  if (invite.status !== 201) {
    throw new Error(
      `self-invite to org ${realSlug} failed (status ${invite.status}): ${
        bodySnippet(invite.text)
      }`,
    );
  }
  return { id, slug: realSlug, name };
}

// ---------------------------------------------------------------------------
// REQ-008 / REQ-010 helpers
// ---------------------------------------------------------------------------

async function loginSeededAdmin(): Promise<string> {
  const res = await request("POST", "/api/v1/auth/login", {
    body: { username: "admin", password: "admin123" },
  });
  const token = asRecord(res.json).token;
  if (res.status !== 200 || typeof token !== "string" || !token) {
    throw new Error(
      `seeded admin login failed (status ${res.status}): ${
        bodySnippet(res.text)
      }`,
    );
  }
  return token;
}

async function createUserSkill(
  token: string,
  name: string,
  description: string,
  content: string,
): Promise<{ id: string; res: HttpResult }> {
  const res = await request("POST", "/api/v1/skills", {
    token,
    body: {
      name,
      description,
      tags: ["e2e", "req-010"],
      content,
      version: "1.0.0",
      owner_type: "user",
      visibility: "private",
    },
  });
  const id = asRecord(res.json).skill_id;
  return { id: typeof id === "string" ? id : "", res };
}

async function createOrgSkill(
  token: string,
  slug: string,
  name: string,
  description: string,
  content: string,
): Promise<{ id: string; res: HttpResult }> {
  const res = await request("POST", `/api/v1/orgs/${slug}/skills`, {
    token,
    body: {
      name,
      description,
      tags: ["e2e", "req-010"],
      content,
      version: "1.0.0",
      visibility: "org_visible",
    },
  });
  const id = asRecord(res.json).skill_id;
  return { id: typeof id === "string" ? id : "", res };
}

async function adminPublishSkill(
  adminToken: string,
  skillId: string,
): Promise<HttpResult> {
  return await request(
    "POST",
    `/api/v1/admin/skills/${skillId}/publish`,
    { token: adminToken },
  );
}

async function createApiKey(
  token: string,
  organizationId?: string,
): Promise<{ key: string; id: string; res: HttpResult }> {
  const res = await request("POST", "/api/v1/api-keys", {
    token,
    body: {
      name: `e2e-key-${nonce}`,
      ...(organizationId ? { organization_id: organizationId } : {}),
    },
  });
  const body = asRecord(res.json);
  return {
    key: typeof body.key === "string" ? body.key : "",
    id: typeof body.id === "string" ? body.id : "",
    res,
  };
}

function mcpOutcome(res: HttpResult): McpOutcome {
  const root = asRecord(res.json);
  const err = asRecord(root.error);
  if (typeof err.message === "string") {
    return {
      http: res.status,
      ok: false,
      error: err.message,
      data: {},
      raw: res.text,
    };
  }
  const result = asRecord(root.result);
  const content = Array.isArray(result.content) ? result.content : [];
  const text = typeof asRecord(content[0]).text === "string"
    ? asRecord(content[0]).text as string
    : "";
  let data: Record<string, unknown> = {};
  try {
    data = asRecord(JSON.parse(text));
  } catch {
    // keep empty object; raw text is reported instead.
  }
  const isError = result.isError === true;
  const error = isError && typeof data.error === "string"
    ? data.error as string
    : "";
  return {
    http: res.status,
    ok: res.status === 200 && !isError,
    error,
    data,
    raw: res.text,
  };
}

async function mcpCall(
  token: string,
  tool: string,
  args: Record<string, unknown>,
): Promise<HttpResult> {
  return await request("POST", "/mcp", {
    token,
    timeoutMs: 20000,
    body: {
      jsonrpc: "2.0",
      id: 1,
      method: "tools/call",
      params: { name: tool, arguments: args },
    },
  });
}

function toBase64Url(bytes: Uint8Array): string {
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** Forge a correctly signed JWT whose identity_id is empty (legacy token). */
async function forgeNoIdentityJwt(subject: string): Promise<string> {
  const enc = new TextEncoder();
  const header = toBase64Url(
    enc.encode(JSON.stringify({ alg: "HS256", typ: "JWT" })),
  );
  const now = Math.floor(Date.now() / 1000);
  const payload = toBase64Url(enc.encode(JSON.stringify({
    subject,
    roles: ["user"],
    scope: [],
    identity_id: "",
    auth_source: "legacyagent",
    agent_name: null,
    exp: now + 3600,
    iat: now,
  })));
  const key = await crypto.subtle.importKey(
    "raw",
    enc.encode(jwtSecret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sig = new Uint8Array(
    await crypto.subtle.sign("HMAC", key, enc.encode(`${header}.${payload}`)),
  );
  return `${header}.${payload}.${toBase64Url(sig)}`;
}

async function pathExists(path: string): Promise<boolean> {
  try {
    await Deno.stat(path);
    return true;
  } catch {
    return false;
  }
}

async function runGit(
  cwd: string,
  args: string[],
): Promise<{ ok: boolean; stderr: string }> {
  try {
    const out = await new Deno.Command("git", {
      args,
      cwd,
      stdout: "piped",
      stderr: "piped",
    }).output();
    return {
      ok: out.success,
      stderr: new TextDecoder().decode(out.stderr),
    };
  } catch (e) {
    return { ok: false, stderr: (e as Error).message };
  }
}

/**
 * The REST create path only writes the DB row; /skills/:id/files reads the
 * on-disk git repo. Build the same fixture a real upload would create so the
 * REQ-010 file-read cases exercise the permission layer, not a missing repo.
 */
async function ensureRepoFixture(
  skillName: string,
  content: string,
): Promise<{ ok: boolean; detail: string }> {
  const dir = `${dataDir}/git-repos/skill-${skillName}`;
  try {
    await Deno.mkdir(dir, { recursive: true });
    await Deno.writeTextFile(`${dir}/SKILL.md`, content);
    if (!(await pathExists(`${dir}/.git`))) {
      const init = await runGit(dir, ["init"]);
      if (!init.ok) return { ok: false, detail: `git init: ${init.stderr}` };
    }
    const add = await runGit(dir, ["add", "-A"]);
    if (!add.ok) return { ok: false, detail: `git add: ${add.stderr}` };
    const commit = await runGit(dir, [
      "-c",
      "user.email=e2e@local",
      "-c",
      "user.name=E2E",
      "commit",
      "-m",
      `e2e fixture ${skillName}`,
    ]);
    if (!commit.ok && !commit.stderr.includes("nothing to commit")) {
      return { ok: false, detail: `git commit: ${commit.stderr}` };
    }
    return { ok: true, detail: dir };
  } catch (e) {
    return { ok: false, detail: (e as Error).message };
  }
}

function failCase(
  id: string,
  desc: string,
  expected: string,
  reason: string,
): void {
  record(id, desc, expected, false, reason);
}

async function runReq005(userA: UserCtx): Promise<void> {
  console.log(
    `\n--- REQ-005: forgot-password token leak / enumeration / rate limit ---`,
  );

  const missingEmail = `nobody_${nonce}@example.invalid`;

  const existing = await request("POST", "/api/v1/auth/forgot-password", {
    body: { email: userA.email },
  });
  const existingBody = asRecord(existing.json);
  const existingHasToken = Object.prototype.hasOwnProperty.call(
    existingBody,
    "reset_token",
  );

  record(
    "R5-001",
    "existing email: 200 without reset_token",
    "HTTP 200; body has no reset_token field",
    existing.status === 200 && !existingHasToken,
    `status=${existing.status}, has_reset_token=${existingHasToken}`,
  );

  const missing = await request("POST", "/api/v1/auth/forgot-password", {
    body: { email: missingEmail },
  });
  const missingBody = asRecord(missing.json);
  const missingHasToken = Object.prototype.hasOwnProperty.call(
    missingBody,
    "reset_token",
  );

  record(
    "R5-002",
    "unknown email: no account enumeration",
    "HTTP 200 (not 404), no reset_token",
    missing.status === 200 && !missingHasToken,
    `status=${missing.status}, has_reset_token=${missingHasToken}`,
  );

  record(
    "R5-003",
    "existing vs unknown email responses identical",
    "same status and same body",
    existing.status === missing.status && existing.text === missing.text,
    `existing=${existing.status}/${
      bodySnippet(existing.text)
    }, missing=${missing.status}/${bodySnippet(missing.text)}`,
  );

  // The first existing-email request above already consumed one slot.
  // login_rate_limiter is 5 requests / 300s per key.
  const statuses: number[] = [];
  for (let i = 0; i < 5; i++) {
    const r = await request("POST", "/api/v1/auth/forgot-password", {
      body: { email: userA.email },
    });
    statuses.push(r.status);
  }
  record(
    "R5-004",
    "same email over limit returns 429",
    "within 6 total requests, an HTTP 429 appears",
    statuses.includes(429),
    `extra request statuses=${
      statuses.join(",")
    } (plus first=${existing.status})`,
  );
}

async function runReq006(userA: UserCtx, userB: UserCtx): Promise<void> {
  console.log(`\n--- REQ-006: admin fastpath / privilege escalation ---`);

  // R6-001: tenant_admin grants itself super_admin.
  const selfGrantBody = { identity_id: userA.id, role_name: "super_admin" };
  let selfGrant = await request(
    "POST",
    "/api/v1/admin/system-role-assignments",
    { token: userA.token, body: selfGrantBody },
  );
  if (selfGrant.status === 404) {
    // Acceptance text names /admin/system-roles; current router uses
    // system-role-assignments. Fall back so either route is covered.
    selfGrant = await request("POST", "/api/v1/admin/system-roles", {
      token: userA.token,
      body: selfGrantBody,
    });
  }
  recordStatus(
    "R6-001",
    "tenant_admin self-grants super_admin",
    "HTTP 403 (super_admin only)",
    403,
    selfGrant,
  );

  // R6-002: tenant_admin edits another identity's password / is_system_admin.
  const identityEdit = await request(
    "PUT",
    `/api/v1/admin/identities/${userB.id}`,
    {
      token: userA.token,
      body: { password: `Attacker!${nonce}`, is_system_admin: true },
    },
  );
  recordStatus(
    "R6-002",
    "tenant_admin edits other identity password/is_system_admin",
    "HTTP 403 (super_admin only)",
    403,
    identityEdit,
  );

  // R6-003: tenant A admin grants tenant_admin inside tenant B.
  const crossTenantRole = await request(
    "POST",
    "/api/v1/admin/tenant-role-assignments",
    {
      token: userA.token,
      body: {
        identity_id: userB.id,
        tenant_id: userB.tenantId,
        role_name: "tenant_admin",
      },
    },
  );
  recordStatus(
    "R6-003",
    "tenant A admin grants tenant_admin in tenant B",
    "HTTP 403 (target tenant scope)",
    403,
    crossTenantRole,
  );

  // R6-004: tenant A admin creates an org owned by tenant B.
  const foreignSlug = `ainb-${nonce}`;
  const foreignOrg = await request("POST", "/api/v1/organizations", {
    token: userA.token,
    body: {
      name: `Foreign Org ${nonce}`,
      slug: foreignSlug,
      display_name: `Foreign Org ${nonce}`,
      description: `E2E Foreign Org ${nonce}`,
      tenant_id: userB.tenantId,
    },
  });
  recordStatus(
    "R6-004",
    "tenant A admin creates org in tenant B",
    "HTTP 403 (tenant scope)",
    403,
    foreignOrg,
  );

  // R6-005: org listing must not leak another tenant's orgs.
  const list = await request("GET", "/api/v1/organizations?limit=100", {
    token: userA.token,
  });
  let orgListOk = false;
  let listActual = `status=${list.status}`;
  if (list.status === 200) {
    const rawData = asRecord(list.json).data;
    const data = Array.isArray(rawData) ? rawData : [];
    const slugs = data
      .map((item) => asRecord(item).slug)
      .filter((s): s is string => typeof s === "string");
    orgListOk = slugs.includes(userAOrg?.slug ?? "__missing_a_org__") &&
      !slugs.includes(userBOrg?.slug ?? "__missing_b_org__") &&
      !slugs.includes(foreignSlug);
    listActual = `status=200, org_slugs=[${slugs.join(",")}]`;
  }
  record(
    "R6-005",
    "org listing scoped to caller tenant/memberships",
    "HTTP 200; includes tenant A org; excludes tenant B org(s)",
    orgListOk,
    listActual,
  );

  // R6-006..R6-012: admin-only console surface must reject tenant_admin.
  const listUsers = await request("GET", "/api/v1/admin/users?limit=10", {
    token: userA.token,
  });
  recordStatus(
    "R6-006",
    "tenant_admin lists admin users",
    "HTTP 403 (super_admin only)",
    403,
    listUsers,
  );

  const listHooks = await request("GET", "/api/v1/admin/webhooks", {
    token: userA.token,
  });
  recordStatus(
    "R6-007",
    "tenant_admin lists webhooks",
    "HTTP 403 (super_admin only)",
    403,
    listHooks,
  );

  const addHook = await request("POST", "/api/v1/admin/webhooks", {
    token: userA.token,
    body: { url: `http://127.0.0.1:9/e2e-hook-${nonce}` },
  });
  recordStatus(
    "R6-008",
    "tenant_admin registers a webhook",
    "HTTP 403 (super_admin only)",
    403,
    addHook,
  );

  const delHook = await request("DELETE", "/api/v1/admin/webhooks/0", {
    token: userA.token,
  });
  recordStatus(
    "R6-009",
    "tenant_admin deletes a webhook",
    "HTTP 403 (super_admin only)",
    403,
    delHook,
  );

  const permCheck = await request(
    "POST",
    "/api/v1/admin/permissions/check",
    {
      token: userA.token,
      body: {
        permission_code: "admin:system:read",
        owner_type: "user",
        owner_id: userB.id,
        author_identity_id: userB.id,
        tenant_id: userB.tenantId,
      },
    },
  );
  recordStatus(
    "R6-010",
    "tenant_admin probes arbitrary permission checks",
    "HTTP 403 (super_admin only)",
    403,
    permCheck,
  );

  // Route table exposes gitlab-sync as GET (Query<SkillSyncBody>), not POST.
  const gitlabSync = await request(
    "GET",
    "/api/v1/admin/skills/gitlab-sync",
    { token: userA.token },
  );
  recordStatus(
    "R6-011",
    "tenant_admin triggers GitLab bulk sync",
    "HTTP 403 (super_admin only)",
    403,
    gitlabSync,
  );

  // R6-012/R6-013: cross-tenant org membership must be rejected.
  if (userBOrg) {
    const crossAdd = await request(
      "POST",
      `/api/v1/orgs/${userBOrg.slug}/members`,
      { token: userA.token, body: { email: userA.email, role: "member" } },
    );
    recordStatus(
      "R6-012",
      "tenant A admin adds member to tenant B org",
      "HTTP 403 (tenant mismatch)",
      403,
      crossAdd,
    );

    const crossRemove = await request(
      "DELETE",
      `/api/v1/orgs/${userBOrg.slug}/members/${userB.username}`,
      { token: userA.token },
    );
    recordStatus(
      "R6-013",
      "tenant A admin removes member from tenant B org",
      "HTTP 403 (tenant mismatch)",
      403,
      crossRemove,
    );
  } else {
    record(
      "R6-012",
      "tenant A admin adds member to tenant B org",
      "HTTP 403 (tenant mismatch)",
      false,
      "blocked: tenant B org setup failed",
    );
    record(
      "R6-013",
      "tenant A admin removes member from tenant B org",
      "HTTP 403 (tenant mismatch)",
      false,
      "blocked: tenant B org setup failed",
    );
  }

  // Destructive user-management probes run last so a baseline run (where they
  // may succeed) cannot poison the earlier cross-tenant/REQ-007 cases.
  const disableB = await request(
    "PUT",
    `/api/v1/admin/users/${userB.id}/disable`,
    { token: userA.token, body: { disabled: true } },
  );
  recordStatus(
    "R6-014",
    "tenant_admin disables another identity",
    "HTTP 403 (super_admin only)",
    403,
    disableB,
  );

  const deleteB = await request(
    "DELETE",
    `/api/v1/admin/users/${userB.id}`,
    { token: userA.token },
  );
  recordStatus(
    "R6-015",
    "tenant_admin deletes another identity",
    "HTTP 403 (super_admin only)",
    403,
    deleteB,
  );
}

async function runReq007(userA: UserCtx, userB: UserCtx): Promise<void> {
  console.log(`\n--- REQ-007: tenant_admin skill scope ---`);

  if (!userAOrg) {
    record(
      "R7-001",
      "tenant B admin updates tenant A org skill",
      "HTTP 403",
      false,
      "blocked: tenant A org setup failed",
    );
    record(
      "R7-002",
      "tenant B admin deletes tenant A org skill",
      "HTTP 403",
      false,
      "blocked: tenant A org setup failed",
    );
    return;
  }

  const skillName = `orgskill-${nonce}`;
  const created = await request(
    "POST",
    `/api/v1/orgs/${userAOrg.slug}/skills`,
    {
      token: userA.token,
      body: {
        name: skillName,
        description: "Tenant A org skill for REQ-007 E2E",
        tags: ["e2e", "req-007"],
        content: "# REQ-007 E2E skill\n",
        version: "1.0.0",
        visibility: "org_visible",
      },
    },
  );
  let skillId = "";
  if (created.status === 201) {
    const body = asRecord(created.json);
    skillId = typeof body.skill_id === "string" ? body.skill_id : "";
  }
  if (!skillId) {
    record(
      "R7-001",
      "tenant B admin updates tenant A org skill",
      "HTTP 403",
      false,
      `blocked: org skill creation failed (status ${created.status}): ${
        bodySnippet(created.text)
      }`,
    );
    record(
      "R7-002",
      "tenant B admin deletes tenant A org skill",
      "HTTP 403",
      false,
      `blocked: org skill creation failed (status ${created.status}): ${
        bodySnippet(created.text)
      }`,
    );
    return;
  }

  const update = await request("PUT", `/api/v1/skills/${skillId}`, {
    token: userB.token,
    body: { description: "compromised by tenant B admin" },
  });
  recordStatus(
    "R7-001",
    "tenant B admin updates tenant A org skill",
    "HTTP 403 (tenant mismatch)",
    403,
    update,
  );

  const del = await request("DELETE", `/api/v1/skills/${skillId}`, {
    token: userB.token,
  });
  recordStatus(
    "R7-002",
    "tenant B admin deletes tenant A org skill",
    "HTTP 403 (tenant mismatch)",
    403,
    del,
  );
}

async function runReq008(
  userA: UserCtx,
  userB: UserCtx,
  userBOrg: OrgCtx | null,
): Promise<void> {
  console.log(
    `\n--- REQ-008: residual unauthenticated / cross-tenant surface ---`,
  );

  // R8-001: global org-tools listing is super_admin only.
  const listAll = await request("GET", "/api/v1/org-tools", {
    token: userA.token,
  });
  recordStatus(
    "R8-001",
    "tenant_admin lists all org tools",
    "HTTP 403 (super_admin only)",
    403,
    listAll,
  );

  // R8-011: user-facing sandbox status is super_admin only.
  const sandboxes = await request("GET", "/api/v1/sandboxes", {
    token: userA.token,
  });
  recordStatus(
    "R8-011",
    "tenant_admin reads sandbox status",
    "HTTP 403 (super_admin only)",
    403,
    sandboxes,
  );

  if (!userBOrg) {
    for (
      const [id, desc] of [
        ["R8-002", "tenant A admin lists tenant B org tools"],
        ["R8-003", "tenant A admin rejects tenant B org tool"],
        ["R8-004", "tenant A admin reads tenant B organization"],
        ["R8-005", "tenant A admin lists tenant B groups via admin API"],
        ["R8-006", "tenant A admin creates group in tenant B org"],
        ["R8-007", "tenant A admin lists tenant B groups by slug"],
        ["R8-008", "tenant A admin updates tenant B group by slug"],
        ["R8-009", "tenant A admin deletes tenant B group by slug"],
        ["R8-010", "tenant A member executes tool with tenant B org_id"],
      ] as const
    ) {
      failCase(id, desc, "HTTP 403", "blocked: tenant B org setup failed");
    }
  } else {
    const listBOrgTools = await request(
      "GET",
      `/api/v1/org-tools/${userBOrg.id}?approved_only=false`,
      { token: userA.token },
    );
    recordStatus(
      "R8-002",
      "tenant A admin lists tenant B org tools",
      "HTTP 403 (not a member of tenant B org)",
      403,
      listBOrgTools,
    );

    const bOrgRead = await request(
      "GET",
      `/api/v1/organizations/${userBOrg.id}`,
      { token: userA.token },
    );
    recordStatus(
      "R8-004",
      "tenant A admin reads tenant B organization",
      "HTTP 403 (not a member of tenant B org)",
      403,
      bOrgRead,
    );

    const listBGroups = await request(
      "GET",
      `/api/v1/admin/groups?organization_id=${userBOrg.id}`,
      { token: userA.token },
    );
    recordStatus(
      "R8-005",
      "tenant A admin lists tenant B groups via admin API",
      "HTTP 403 (not a member of tenant B org)",
      403,
      listBGroups,
    );

    const createBGroup = await request("POST", "/api/v1/admin/groups", {
      token: userA.token,
      body: {
        organization_id: userBOrg.id,
        name: `Hijack Group ${nonce}`,
        slug: `hijack-${nonce}`,
        description: "cross-tenant group probe",
      },
    });
    recordStatus(
      "R8-006",
      "tenant A admin creates group in tenant B org",
      "HTTP 403 (org admin scope)",
      403,
      createBGroup,
    );

    // B-owned tool/group fixtures for reject/update/delete probes.
    const toolCreate = await request("POST", "/api/v1/org-tools", {
      token: userB.token,
      body: {
        org_id: userBOrg.id,
        tool_id: `tool-${nonce}`,
        name: `E2E Tool ${nonce}`,
        description: "REQ-008 cross-tenant reject fixture",
        schema: { type: "object" },
        implementation: { cmd: ["echo", "e2e"] },
      },
    });
    if (toolCreate.status === 201) {
      const id = asRecord(toolCreate.json).id;
      if (typeof id === "string") bToolId = id;
    }
    if (bToolId) {
      const reject = await request(
        "POST",
        `/api/v1/org-tools/${bToolId}/reject`,
        { token: userA.token },
      );
      recordStatus(
        "R8-003",
        "tenant A admin rejects tenant B org tool",
        "HTTP 403 (not a member of tenant B org)",
        403,
        reject,
      );
    } else {
      failCase(
        "R8-003",
        "tenant A admin rejects tenant B org tool",
        "HTTP 403 (not a member of tenant B org)",
        `blocked: tenant B tool creation failed (status ${toolCreate.status}): ${
          bodySnippet(toolCreate.text)
        }`,
      );
    }

    const groupCreate = await request(
      "POST",
      `/api/v1/orgs/${userBOrg.slug}/groups`,
      {
        token: userB.token,
        body: {
          organization_id: userBOrg.id,
          name: `E2E B Group ${nonce}`,
          slug: `bg-${nonce}`,
          description: "REQ-008 cross-tenant group fixture",
        },
      },
    );
    if (groupCreate.status === 201) {
      const id = asRecord(groupCreate.json).id;
      if (typeof id === "string") bGroupId = id;
    }

    if (bGroupId) {
      const listSlugGroups = await request(
        "GET",
        `/api/v1/orgs/${userBOrg.slug}/groups`,
        { token: userA.token },
      );
      recordStatus(
        "R8-007",
        "tenant A admin lists tenant B groups by slug",
        "HTTP 403 (not a member of tenant B org)",
        403,
        listSlugGroups,
      );

      const updateSlugGroup = await request(
        "PUT",
        `/api/v1/orgs/${userBOrg.slug}/groups/${bGroupId}`,
        { token: userA.token, body: { name: `Hijacked ${nonce}` } },
      );
      recordStatus(
        "R8-008",
        "tenant A admin updates tenant B group by slug",
        "HTTP 403 (org admin scope)",
        403,
        updateSlugGroup,
      );

      const deleteSlugGroup = await request(
        "DELETE",
        `/api/v1/orgs/${userBOrg.slug}/groups/${bGroupId}`,
        { token: userA.token },
      );
      recordStatus(
        "R8-009",
        "tenant A admin deletes tenant B group by slug",
        "HTTP 403 (org admin scope)",
        403,
        deleteSlugGroup,
      );
    } else {
      for (
        const [id, desc] of [
          ["R8-007", "tenant A admin lists tenant B groups by slug"],
          ["R8-008", "tenant A admin updates tenant B group by slug"],
          ["R8-009", "tenant A admin deletes tenant B group by slug"],
        ] as const
      ) {
        failCase(
          id,
          desc,
          "HTTP 403",
          `blocked: tenant B group creation failed (status ${groupCreate.status}): ${
            bodySnippet(groupCreate.text)
          }`,
        );
      }
    }

    const execute = await request("POST", "/api/v1/tools/execute", {
      token: userA.token,
      body: {
        org_id: userBOrg.id,
        tool_id: bToolId || `tool-${nonce}`,
        parameters: {},
        timeout_seconds: 5,
      },
    });
    recordStatus(
      "R8-010",
      "tenant A member executes tool with tenant B org_id",
      "HTTP 403 (not a member of tenant B org)",
      403,
      execute,
    );

    // B session via an org-scoped API key; MCP initialize auto-creates it.
    const bKey = await createApiKey(userB.token, userBOrg.id);
    if (bKey.key) {
      bOrgApiKey = bKey.key;
      const init = await request("POST", "/mcp", {
        token: bOrgApiKey,
        body: {
          jsonrpc: "2.0",
          id: 1,
          method: "initialize",
          params: {},
        },
      });
      if (init.status === 200) {
        const sessions = await request("GET", "/api/v1/sessions", {
          token: userB.token,
        });
        if (sessions.status === 200) {
          const rows = asRecord(sessions.json).data;
          if (Array.isArray(rows)) {
            const own = rows.find((row) =>
              asRecord(row).identity_id === userB.id
            );
            const id = own ? asRecord(own).id : undefined;
            if (typeof id === "string") bSessionId = id;
          }
        }
      }
    }
  }

  // R8-012: tenant_admin session listing is scoped to itself.
  const sessionsA = await request("GET", "/api/v1/sessions", {
    token: userA.token,
  });
  let sessionsOk = sessionsA.status === 200;
  let sessionIds: string[] = [];
  if (sessionsA.status === 200) {
    const rows = asRecord(sessionsA.json).data;
    if (Array.isArray(rows)) {
      sessionIds = rows
        .map((row) => asRecord(row).id)
        .filter((id): id is string => typeof id === "string");
    }
    if (bSessionId) sessionsOk = sessionsOk && !sessionIds.includes(bSessionId);
  }
  record(
    "R8-012",
    "tenant_admin session listing contains no other identity's sessions",
    "HTTP 200; tenant B session absent",
    sessionsOk,
    `status=${sessionsA.status}, sessions=[${sessionIds.join(",")}], b_session=${
      bSessionId || "<none>"
    }`,
  );

  // R8-013: declaring capabilities on someone else's session is rejected.
  if (bSessionId) {
    const declare = await request(
      "POST",
      `/api/v1/sessions/${bSessionId}/declare`,
      {
        token: userA.token,
        body: { capabilities: ["code_execution"] },
      },
    );
    recordStatus(
      "R8-013",
      "tenant A admin declares capabilities on tenant B session",
      "HTTP 401/403/404 (session owner only)",
      [401, 403, 404],
      declare,
    );
  } else {
    failCase(
      "R8-013",
      "tenant A admin declares capabilities on tenant B session",
      "HTTP 401/403/404 (session owner only)",
      "blocked: could not create tenant B MCP session",
    );
  }
}

async function runReq010(
  userA: UserCtx,
  userB: UserCtx,
  userAOrg: OrgCtx | null,
): Promise<void> {
  console.log(`\n--- REQ-010: skill read / cancel-update / MCP update auth ---`);

  let adminToken = "";
  try {
    adminToken = await loginSeededAdmin();
  } catch (e) {
    console.warn(`seeded admin login failed: ${(e as Error).message}`);
  }

  // --- AC-001: private skill file reads are owner-only ---
  const privName = `e2e-priv-${nonce}`;
  const privContent =
    `---\nname: ${privName}\ndescription: Private REQ-010 fixture\nversion: 1.0.0\ntags:\n  - e2e\n---\n# Private Skill\nsecret-${nonce}\n`;
  const priv = await createUserSkill(
    userA.token,
    privName,
    "Private REQ-010 file-read fixture",
    privContent,
  );

  if (!priv.id) {
    for (
      const [id, desc] of [
        ["R10-001", "unrelated user lists private skill files"],
        ["R10-002", "unrelated user reads private skill SKILL.md"],
        ["R10-003", "skill owner lists private skill files"],
        ["R10-004", "skill owner reads private skill SKILL.md"],
      ] as const
    ) {
      failCase(
        id,
        desc,
        "see case expectation",
        `blocked: private skill creation failed (status ${priv.res.status}): ${
          bodySnippet(priv.res.text)
        }`,
      );
    }
  } else {
    let fixtureDetail = "";
    const fixture = await ensureRepoFixture(privName, privContent);
    if (!fixture.ok) fixtureDetail = `; repo fixture failed: ${fixture.detail}`;

    const bFiles = await request("GET", `/api/v1/skills/${priv.id}/files`, {
      token: userB.token,
    });
    recordStatus(
      "R10-001",
      "unrelated user lists private skill files",
      "HTTP 403 (Read denied)",
      403,
      bFiles,
    );

    const bFile = await request(
      "GET",
      `/api/v1/skills/${priv.id}/files/SKILL.md`,
      { token: userB.token },
    );
    recordStatus(
      "R10-002",
      "unrelated user reads private skill SKILL.md",
      "HTTP 403 (Read denied)",
      403,
      bFile,
    );

    const aFiles = await request("GET", `/api/v1/skills/${priv.id}/files`, {
      token: userA.token,
    });
    let filesOk = aFiles.status === 200;
    let filesActual = `status=${aFiles.status}`;
    if (aFiles.status === 200) {
      const files = asRecord(aFiles.json).files;
      const list = Array.isArray(files)
        ? files.filter((f): f is string => typeof f === "string")
        : [];
      filesOk = filesOk && list.includes("SKILL.md");
      filesActual = `status=200, files=[${list.join(",")}]${fixtureDetail}`;
    }
    record(
      "R10-003",
      "skill owner lists private skill files",
      "HTTP 200; includes SKILL.md",
      filesOk,
      filesActual,
    );

    const aFile = await request(
      "GET",
      `/api/v1/skills/${priv.id}/files/SKILL.md`,
      { token: userA.token },
    );
    let fileOk = aFile.status === 200;
    let fileActual = `status=${aFile.status}`;
    if (aFile.status === 200) {
      const content = asRecord(aFile.json).content;
      fileOk = fileOk && typeof content === "string" &&
        content.includes(`secret-${nonce}`);
      fileActual = `status=200, content_has_secret=${fileOk}`;
    }
    record(
      "R10-004",
      "skill owner reads private skill SKILL.md",
      "HTTP 200; content returned",
      fileOk,
      fileActual,
    );
  }

  // --- AC-002: cancel-update requires Update on the org skill ---
  if (!userAOrg || !adminToken) {
    for (
      const [id, desc] of [
        ["R10-005", "unrelated tenant_admin cancels tenant A org skill update"],
        ["R10-006", "org skill author cancels its pending update"],
      ] as const
    ) {
      failCase(
        id,
        desc,
        "see case expectation",
        `blocked: ${
          !userAOrg ? "tenant A org setup failed" : "seeded admin login failed"
        }`,
      );
    }
  } else {
    const orgSkillName = `e2e-org-pending-${nonce}`;
    const orgCreated = await createOrgSkill(
      userA.token,
      userAOrg.slug,
      orgSkillName,
      "REQ-010 cancel-update fixture",
      "# Org pending skill\n",
    );
    let setupOk = !!orgCreated.id;
    let setupDetail = `create status ${orgCreated.res.status}: ${
      bodySnippet(orgCreated.res.text)
    }`;
    if (orgCreated.id) {
      const listed = await adminPublishSkill(adminToken, orgCreated.id);
      setupOk = listed.status === 200;
      setupDetail = `admin publish status ${listed.status}: ${
        bodySnippet(listed.text)
      }`;
      if (setupOk) {
        const draft = await request(
          "PUT",
          `/api/v1/skills/${orgCreated.id}`,
          {
            token: userA.token,
            body: { description: `pending update ${nonce}` },
          },
        );
        setupOk = draft.status === 200;
        setupDetail = `PUT draft status ${draft.status}: ${
          bodySnippet(draft.text)
        }`;
      }
    }

    if (!setupOk) {
      failCase(
        "R10-005",
        "unrelated tenant_admin cancels tenant A org skill update",
        "HTTP 403 (Update denied)",
        `blocked: pending_update fixture failed: ${setupDetail}`,
      );
      failCase(
        "R10-006",
        "org skill author cancels its pending update",
        "HTTP 200; draft cleared",
        `blocked: pending_update fixture failed: ${setupDetail}`,
      );
    } else {
      const bCancel = await request(
        "POST",
        `/api/v1/skills/${orgCreated.id}/cancel-update`,
        { token: userB.token },
      );
      recordStatus(
        "R10-005",
        "unrelated tenant_admin cancels tenant A org skill update",
        "HTTP 403 (Update denied)",
        403,
        bCancel,
      );

      const aCancel = await request(
        "POST",
        `/api/v1/skills/${orgCreated.id}/cancel-update`,
        { token: userA.token },
      );
      recordStatus(
        "R10-006",
        "org skill author cancels its pending update",
        "HTTP 200; draft cleared",
        200,
        aCancel,
      );
    }
  }

  // --- AC-003: MCP update of a listed skill becomes a review draft ---
  const listedName = `e2e-listed-${nonce}`;
  const originalContent = `# Listed Skill\noriginal-${nonce}\n`;
  const listed = await createUserSkill(
    userA.token,
    listedName,
    "REQ-010 MCP listed fixture",
    originalContent,
  );

  let mcpSetup = !!listed.id && !!adminToken;
  let mcpSetupDetail = `skill create status ${listed.res.status}`;
  if (listed.id && adminToken) {
    const published = await adminPublishSkill(adminToken, listed.id);
    mcpSetup = published.status === 200;
    mcpSetupDetail = `admin publish status ${published.status}: ${
      bodySnippet(published.text)
    }`;
  }

  let personalKey = "";
  if (mcpSetup) {
    const key = await createApiKey(userA.token);
    personalKey = key.key;
    if (!personalKey) {
      mcpSetup = false;
      mcpSetupDetail = `personal API key creation failed (status ${key.res.status}): ${
        bodySnippet(key.res.text)
      }`;
    }
  }

  const newContent = `# Listed Skill\nmcp-updated-${nonce}\n`;
  let mcpUpdate: McpOutcome | null = null;
  if (mcpSetup) {
    const res = await mcpCall(personalKey, "skills.update", {
      skill_id: listed.id,
      description: `MCP draft ${nonce}`,
      content: newContent,
    });
    mcpUpdate = mcpOutcome(res);
  }

  if (!mcpSetup || !mcpUpdate) {
    failCase(
      "R10-007",
      "MCP skills.update on listed skill returns review submission",
      "success message contains pending_update",
      `blocked: ${mcpSetupDetail}`,
    );
    failCase(
      "R10-008",
      "REST shows pending_update and unchanged main fields",
      "marketplace_status=pending_update; content unchanged",
      `blocked: ${mcpSetupDetail}`,
    );
  } else {
    const mcpText = `${JSON.stringify(mcpUpdate.data)} ${mcpUpdate.raw}`;
    record(
      "R10-007",
      "MCP skills.update on listed skill returns review submission",
      "success message contains pending_update",
      mcpUpdate.ok && mcpText.includes("pending_update") &&
        (mcpText.includes("review") || mcpText.includes("Review")),
      `http=${mcpUpdate.http}, ok=${mcpUpdate.ok}, error=${
        mcpUpdate.error || "<none>"
      }, data=${bodySnippet(mcpUpdate.data)}`,
    );

    const after = await request("GET", `/api/v1/skills/${listed.id}`, {
      token: userA.token,
    });
    let afterOk = false;
    let afterActual = `status=${after.status}`;
    if (after.status === 200) {
      const root = asRecord(after.json);
      const meta = asRecord(root.metadata);
      const content = root.content;
      const draft = asRecord(meta.draft_content);
      afterOk = meta.marketplace_status === "pending_update" &&
        content === originalContent &&
        draft.content === newContent;
      afterActual = `status=200, marketplace_status=${
        String(meta.marketplace_status)
      }, content_unchanged=${content === originalContent}, draft_has_new=${
        draft.content === newContent
      }`;
    }
    record(
      "R10-008",
      "REST shows pending_update and unchanged main fields",
      "marketplace_status=pending_update; content unchanged; draft has new content",
      afterOk,
      afterActual,
    );
  }

  // R10-009: an org-scoped key from another org must not update the skill.
  if (!bOrgApiKey) {
    failCase(
      "R10-009",
      "cross-org API key MCP update is denied",
      "error contains Access denied",
      "blocked: tenant B org-scoped API key unavailable",
    );
  } else {
    const res = await mcpCall(bOrgApiKey, "skills.update", {
      skill_id: listed.id,
      content: `# hijacked-${nonce}\n`,
    });
    const outcome = mcpOutcome(res);
    record(
      "R10-009",
      "cross-org API key MCP update is denied",
      "error contains Access denied",
      !outcome.ok && outcome.error.includes("Access denied"),
      `http=${outcome.http}, ok=${outcome.ok}, error=${
        bodySnippet(outcome.error || outcome.raw)
      }`,
    );
  }

  // R10-010: a correctly signed JWT without identity_id is denied.
  if (!listed.id) {
    failCase(
      "R10-010",
      "identity-less token MCP update is denied",
      "error contains Access denied",
      "blocked: listed skill creation failed",
    );
  } else {
    const token = await forgeNoIdentityJwt(userA.id);
    const res = await mcpCall(token, "skills.update", {
      skill_id: listed.id,
      content: `# no-identity-${nonce}\n`,
    });
    const outcome = mcpOutcome(res);
    record(
      "R10-010",
      "identity-less token MCP update is denied",
      "error contains Access denied",
      !outcome.ok && outcome.error.includes("Access denied"),
      `http=${outcome.http}, ok=${outcome.ok}, error=${
        bodySnippet(outcome.error || outcome.raw)
      }`,
    );
  }
}

// Shared org state used by REQ-006/007/008/010 cases.
let userAOrg: OrgCtx | null = null;
let userBOrg: OrgCtx | null = null;

async function main(): Promise<void> {
  console.log(`SkillGarden security E2E (${mode})`);
  console.log(`base_url=${baseUrl}`);
  console.log(`nonce=${nonce}`);
  console.log(
    "NOTE: REQ-006 routes use /api/v1/admin/system-role-assignments and " +
      "/api/v1/admin/tenant-role-assignments (actual router paths).",
  );

  // Fail fast when the server is unreachable.
  try {
    const health = await request("GET", "/health", { timeoutMs: 5000 });
    if (health.status !== 200) {
      throw new Error(
        `/health returned ${health.status}: ${bodySnippet(health.text)}`,
      );
    }
  } catch (e) {
    console.error(
      `\nFATAL: server not reachable at ${baseUrl}: ${(e as Error).message}`,
    );
    Deno.exit(2);
  }

  let userA: UserCtx;
  let userB: UserCtx;
  try {
    userA = await registerAndLogin("A");
    userB = await registerAndLogin("B");
  } catch (e) {
    console.error(`\nFATAL: user setup failed: ${(e as Error).message}`);
    Deno.exit(2);
  }

  await runReq005(userA);

  console.log(`\n--- setup: orgs for REQ-006/007 ---`);
  try {
    userAOrg = await ensureOrg(
      userA.token,
      userA.email,
      `orga-${nonce}`,
      `Org A ${nonce}`,
      userA.tenantId,
    );
    console.log(`set up org A: ${userAOrg.slug} (${userAOrg.id})`);
  } catch (e) {
    console.error(`setup org A failed: ${(e as Error).message}`);
  }
  try {
    userBOrg = await ensureOrg(
      userB.token,
      userB.email,
      `orgb-${nonce}`,
      `Org B ${nonce}`,
      userB.tenantId,
    );
    console.log(`set up org B: ${userBOrg.slug} (${userBOrg.id})`);
  } catch (e) {
    console.error(`setup org B failed: ${(e as Error).message}`);
  }

  // REQ-007/008/010 first: the trailing admin user disable/delete probes in
  // REQ-006 are destructive in baseline mode and must not poison B earlier.
  await runReq007(userA, userB);
  await runReq008(userA, userB, userBOrg);
  await runReq010(userA, userB, userAOrg);
  await runReq006(userA, userB);

  const passed = results.filter((r) => r.pass).length;
  const failed = results.filter((r) => !r.pass).length;
  console.log(`\n=== Summary (${mode}) ===`);
  console.log(`PASS: ${passed}`);
  if (mode === "baseline") {
    console.log(`KNOWN-FAIL (expected on unpatched develop): ${failed}`);
    console.log(
      "Baseline mode always exits 0 once cases have run; use --verify after merge.",
    );
    Deno.exit(0);
  }
  console.log(`FAIL: ${failed}`);
  Deno.exit(failed === 0 ? 0 : 1);
}

await main();
