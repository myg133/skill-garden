#!/usr/bin/env -S deno run --allow-net --allow-env
/**
 * API key scope + RBAC permission matrix.
 *
 *   deno run --allow-net --allow-env tests/e2e/agent_permissions_e2e.ts
 */

const baseUrl = (Deno.env.get("E2E_BASE_URL") ?? "http://127.0.0.1:8080").replace(/\/+$/, "");
const nonce = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
const password = `E2ePass!${nonce}`;
const checks: { name: string; pass: boolean; detail: string }[] = [];
const cleanup: (() => Promise<void>)[] = [];
const keyIds = new Map<string, string>();

function assert(value: unknown, message: string): asserts value {
  if (!value) throw new Error(message);
}
function check(name: string, pass: boolean, detail = "") {
  checks.push({ name, pass, detail });
  console.log(`${pass ? "PASS" : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`);
}
async function req(path: string, token: string | null, init: RequestInit = {}) {
  const headers = new Headers(init.headers);
  headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const res = await fetch(`${baseUrl}${path}`, { ...init, headers });
  const text = await res.text();
  let json: any = null;
  try { json = text ? JSON.parse(text) : null; } catch { /* non-json */ }
  return { status: res.status, json, text };
}
async function keyFor(token: string, identityId: string | null, name: string, scopes: string[], rate = 1000, expires?: string) {
  const body: Record<string, unknown> = { name, scopes, rate_limit: rate };
  if (identityId) body.identity_id = identityId;
  if (expires) body.expires_at = expires;
  const endpoint = identityId ? "/api/v1/admin/api-keys" : "/api/v1/api-keys";
  const res = await req(endpoint, token, { method: "POST", body: JSON.stringify(body) });
  assert(res.json?.key, `api key create failed: ${res.status} ${res.text}`);
  keyIds.set(name, res.json.id);
  cleanup.push(async () => { await req(`/api/v1/admin/api-keys/${res.json.id}`, token, { method: "DELETE" }); });
  return res.json.key as string;
}
async function register(label: string) {
  const username = `perm${label}_${nonce}`;
  const reg = await req("/api/v1/auth/register", null, {
    method: "POST",
    body: JSON.stringify({ username, display_name: `Perm ${label}`, email: `${username}@e2e.local`, password, tenant_name: `PermTenant${label}-${nonce}` }),
  });
  assert(reg.status === 201 || reg.status === 200, `register ${label} failed: ${reg.status} ${reg.text}`);
  const login = await req("/api/v1/auth/login", null, { method: "POST", body: JSON.stringify({ username, password }) });
  assert(login.json?.token, `login ${label} failed: ${login.status} ${login.text}`);
  return { token: login.json.token as string, id: login.json.user.id as string, username, tenantId: login.json.user.tenant_roles?.[0]?.tenant_id as string };
}
async function createSkill(token: string, label: string) {
  const res = await req("/api/v1/skills", token, {
    method: "POST",
    body: JSON.stringify({ name: `perm-${label}-${nonce}`, description: "permission matrix fixture", tags: ["e2e"], content: `# ${label}\n`, version: "1.0.0", owner_type: "user", visibility: "private" }),
  });
  assert(res.status === 201 && res.json?.skill_id, `create skill ${label} failed: ${res.status} ${res.text}`);
  cleanup.push(async () => { await req(`/api/v1/skills/${res.json.skill_id}`, token, { method: "DELETE" }); });
  return res.json.skill_id as string;
}

try {
  const login = await req("/api/v1/auth/login", null, { method: "POST", body: JSON.stringify({ username: Deno.env.get("E2E_ADMIN_USERNAME") ?? "admin", password: Deno.env.get("E2E_ADMIN_PASSWORD") ?? "admin123" }) });
  assert(login.json?.token, `admin login failed: ${login.status} ${login.text}`);
  const admin = login.json.token as string;
  const adminId = login.json.user.id as string;

  const userA = await register("A");
  cleanup.push(async () => { await req(`/api/v1/admin/identities/${userA.id}`, admin, { method: "DELETE" }); });
  const userB = await register("B");
  cleanup.push(async () => { await req(`/api/v1/admin/identities/${userB.id}`, admin, { method: "DELETE" }); });

  const readKey = await keyFor(admin, null, `read-${nonce}`, ["skills:read"]);
  const writeKey = await keyFor(admin, null, `write-${nonce}`, ["skills:write"]);
  const emptyKey = await keyFor(admin, null, `legacy-${nonce}`, []);
  const revokedKey = await keyFor(admin, null, `revoked-${nonce}`, ["skills:read"]);
  const limitedKey = await keyFor(admin, null, `limited-${nonce}`, ["skills:read"], 1);
  const expiredKey = await keyFor(admin, null, `expired-${nonce}`, ["skills:read"], 1000, new Date(Date.now() - 60_000).toISOString());

  const readList = await req("/api/v1/skills?limit=1", readKey);
  check("read scope allows list", readList.status === 200, `${readList.status}`);
  const readCreate = await req("/api/v1/skills", readKey, { method: "POST", body: JSON.stringify({ name: `denied-${nonce}`, description: "x", tags: ["e2e"], content: "# x\n" }) });
  check("read scope denies create", readCreate.status === 403, `${readCreate.status}`);

  const writeCreate = await createSkillFor(writeKey, "write");
  check("write scope allows create", !!writeCreate, writeCreate ? "created" : "failed");
  if (writeCreate) {
    const writeGet = await req(`/api/v1/skills/${writeCreate}`, writeKey);
    check("write scope denies read", writeGet.status === 403, `${writeGet.status}`);
  }

  const legacyCreate = await createSkillFor(emptyKey, "legacy");
  const legacyList = await req("/api/v1/skills?limit=1", emptyKey);
  check("legacy empty scopes remain compatible", !!legacyCreate && legacyList.status === 200, `${legacyList.status}`);

  const deleted = await req(`/api/v1/admin/api-keys/${keyIds.get(`revoked-${nonce}`)}`, admin, { method: "DELETE" });
  const revokedUse = await req("/api/v1/skills?limit=1", revokedKey);
  check("revoked key denied", deleted.status === 200 && revokedUse.status === 401, `${deleted.status}/${revokedUse.status}`);

  const expiredUse = await req("/api/v1/skills?limit=1", expiredKey);
  check("expired key denied", expiredUse.status === 401, `${expiredUse.status}`);

  const firstLimited = await req("/api/v1/skills?limit=1", limitedKey);
  const secondLimited = await req("/api/v1/skills?limit=1", limitedKey);
  check("rate limit returns 429", firstLimited.status === 200 && secondLimited.status === 429, `${firstLimited.status}/${secondLimited.status}`);

  const skillA = await createSkill(userA.token, "a");
  const skillB = await createSkill(userB.token, "b");
  const invalidVisibility = await req("/api/v1/skills", admin, {
    method: "POST",
    body: JSON.stringify({ name: `bad-vis-${nonce}`, description: "x", tags: ["e2e"], content: "# x\n", visibility: "public" }),
  });
  check("invalid visibility rejected", invalidVisibility.status === 400, `${invalidVisibility.status}`);

  const crossGet = await req(`/api/v1/skills/${skillA}`, userB.token);
  const adminGet = await req(`/api/v1/skills/${skillA}`, admin);
  check("cross-tenant private skill denied", [403, 404].includes(crossGet.status), `${crossGet.status}`);
  check("super admin reads private skill", adminGet.status === 200, `${adminGet.status}`);

  const agent = await req("/api/v1/admin/identities", admin, {
    method: "POST",
    body: JSON.stringify({ identity_type: "agent", name: `perm-agent-${nonce}`, display_name: "Perm Agent", tenant_id: userA.tenantId }),
  });
  assert(agent.json?.id, `agent identity create failed: ${agent.status} ${agent.text}`);
  cleanup.push(async () => { await req(`/api/v1/admin/identities/${agent.json.id}`, admin, { method: "DELETE" }); });
  const agentKey = await keyFor(admin, agent.json.id, `agent-${nonce}`, ["skills:read"]);
  const agentList = await req("/api/v1/skills?limit=1", agentKey);
  check("agent identity API key works", agentList.status === 200, `${agentList.status}`);

  const mcpRead = await req("/mcp", readKey, {
    method: "POST",
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: "skills.list", arguments: { limit: 1 } } }),
  });
  const mcpWrite = await req("/mcp", writeKey, {
    method: "POST",
    body: JSON.stringify({ jsonrpc: "2.0", id: 2, method: "tools/call", params: { name: "skills.list", arguments: { limit: 1 } } }),
  });
  check("MCP scope: read allows skills.list", mcpRead.status === 200 && !mcpRead.json?.error, `${mcpRead.status}`);
  check("MCP scope: write denies skills.list", mcpWrite.status === 200 && !!mcpWrite.json?.error, `${mcpWrite.status}`);

  void skillB;
  const failed = checks.filter((c) => !c.pass);
  console.log(`\n${checks.length - failed.length}/${checks.length} checks passed`);
  if (failed.length) Deno.exit(1);
} finally {
  for (const fn of cleanup.reverse()) await fn().catch(() => {});
}

async function createSkillFor(token: string, label: string): Promise<string> {
  const res = await req("/api/v1/skills", token, {
    method: "POST",
    body: JSON.stringify({ name: `scope-${label}-${nonce}`, description: "scope fixture", tags: ["e2e"], content: `# ${label}\n`, version: "1.0.0", owner_type: "user", visibility: "private" }),
  });
  if (res.status !== 201 || !res.json?.skill_id) return "";
  cleanup.push(async () => { await req(`/api/v1/skills/${res.json.skill_id}`, token, { method: "DELETE" }); });
  return res.json.skill_id as string;
}
