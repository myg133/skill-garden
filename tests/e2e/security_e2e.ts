#!/usr/bin/env -S deno run --allow-net --allow-env
/**
 * AionHive security E2E for REQ-005 / REQ-006 / REQ-007.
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

// Shared org state used by REQ-006/007 cases.
let userAOrg: OrgCtx | null = null;
let userBOrg: OrgCtx | null = null;

async function main(): Promise<void> {
  console.log(`AionHive security E2E (${mode})`);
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

  // REQ-007 first: the trailing admin user disable/delete probes in REQ-006
  // are destructive in baseline mode and must not poison B before REQ-007.
  await runReq007(userA, userB);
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
