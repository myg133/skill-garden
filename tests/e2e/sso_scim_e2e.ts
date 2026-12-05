#!/usr/bin/env -S deno run --allow-net --allow-env
/**
 * Tenant SSO (OIDC) and SCIM E2E. Requires a running server and the seeded
 * admin account.
 *
 *   deno run --allow-net --allow-env tests/e2e/sso_scim_e2e.ts
 */

const baseUrl = (Deno.env.get("E2E_BASE_URL") ?? "http://127.0.0.1:8080").replace(/\/+$/, "");
const adminUsername = Deno.env.get("E2E_ADMIN_USERNAME") ?? "admin";
const adminPassword = Deno.env.get("E2E_ADMIN_PASSWORD") ?? "admin123";
const nonce = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

function assert(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Error(message);
}

async function jsonRequest(path: string, token: string | null, init: RequestInit = {}) {
  const headers = new Headers(init.headers);
  headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const res = await fetch(`${baseUrl}${path}`, { ...init, headers, redirect: "manual" });
  const text = await res.text();
  let json: any = null;
  try { json = text ? JSON.parse(text) : null; } catch { /* non-JSON */ }
  return { status: res.status, headers: res.headers, json, text };
}

const checks: { name: string; pass: boolean; detail: string }[] = [];
function check(name: string, condition: boolean, detail = "") {
  checks.push({ name, pass: condition, detail });
  console.log(`${condition ? "PASS" : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`);
}

let mockServer: any = null;
try {
  const login = await jsonRequest("/api/v1/auth/login", null, {
    method: "POST",
    body: JSON.stringify({ username: adminUsername, password: adminPassword }),
  });
  assert(login.json?.token, `admin login failed: ${login.status} ${login.text}`);
  const adminToken = login.json.token as string;

  const tenants = await jsonRequest("/api/v1/admin/tenants", adminToken);
  assert(Array.isArray(tenants.json?.data), "tenant list failed");
  const tenant = tenants.json.data.find((t: any) => t.is_default) ?? tenants.json.data[0];
  assert(tenant?.id, "no tenant available");

  let mockPort = 0;
  const ready = new Promise<void>((resolve) => {
    mockServer = Deno.serve({
      hostname: "127.0.0.1",
      port: 0,
      onListen: ({ port }) => { mockPort = port; resolve(); },
    }, (req) => {
      const url = new URL(req.url);
      if (url.pathname === "/.well-known/openid-configuration") {
        return Response.json({
          issuer: `http://127.0.0.1:${mockPort}`,
          authorization_endpoint: `http://127.0.0.1:${mockPort}/authorize`,
          token_endpoint: `http://127.0.0.1:${mockPort}/token`,
          userinfo_endpoint: `http://127.0.0.1:${mockPort}/userinfo`,
          jwks_uri: `http://127.0.0.1:${mockPort}/jwks`,
        });
      }
      if (url.pathname === "/authorize") {
        const redirect = url.searchParams.get("redirect_uri")!;
        const state = url.searchParams.get("state")!;
        const sep = redirect.includes("?") ? "&" : "?";
        return Response.redirect(`${redirect}${sep}code=e2e-${nonce}&state=${encodeURIComponent(state)}`, 302);
      }
      if (url.pathname === "/token") {
        return Response.json({ access_token: `access-${nonce}`, token_type: "Bearer", expires_in: 3600 });
      }
      if (url.pathname === "/userinfo") {
        return Response.json({
          sub: `oidc-${nonce}`,
          email: `oidc-${nonce}@example.com`,
          name: "E2E OIDC User",
          preferred_username: `oidc_${nonce}`,
        });
      }
      if (url.pathname === "/jwks") return Response.json({ keys: [] });
      return new Response("not found", { status: 404 });
    });
  });
  await ready;

  const idpSave = await jsonRequest(`/api/v1/tenants/${tenant.id}/idp/oidc`, adminToken, {
    method: "PUT",
    body: JSON.stringify({
      enabled: true,
      config: {
        issuer: `http://127.0.0.1:${mockPort}`,
        client_id: "skillgarden-e2e",
        redirect_uri: `${baseUrl}/api/v1/auth/sso/oidc/callback`,
      },
      client_secret: "e2e-secret",
    }),
  });
  check("OIDC config saved", idpSave.status === 200, `${idpSave.status}`);

  const start = await fetch(
    `${baseUrl}/api/v1/auth/sso/oidc/start?tenant=${encodeURIComponent(tenant.slug)}&redirect_to=${encodeURIComponent("/login?tenant=" + tenant.slug)}`,
    { redirect: "manual" },
  );
  const authorizeUrl = start.headers.get("location");
  check("OIDC start redirects", start.status === 302 && !!authorizeUrl, `${start.status}`);
  assert(authorizeUrl, "missing authorize redirect");

  const authorize = await fetch(authorizeUrl, { redirect: "manual" });
  const callbackUrl = authorize.headers.get("location");
  assert(callbackUrl, "mock IdP did not redirect back");
  const callback = await fetch(callbackUrl, { redirect: "manual" });
  const loginLocation = callback.headers.get("location") ?? "";
  check("OIDC callback issues session", callback.status === 302 && loginLocation.includes("token="), `${callback.status}`);
  const sessionToken = new URL(loginLocation, baseUrl).searchParams.get("token");

  if (sessionToken) {
    const me = await jsonRequest("/api/v1/users/me", sessionToken);
    check("SSO token authenticates", me.status === 200, `${me.status}`);
    check("SSO provisioning maps user", me.json?.email === `oidc-${nonce}@example.com`, me.json?.email ?? "");
  }

  const scimEnable = await jsonRequest(`/api/v1/tenants/${tenant.id}/scim`, adminToken, {
    method: "PUT",
    body: JSON.stringify({ enabled: true }),
  });
  check("SCIM enabled", scimEnable.status === 200, `${scimEnable.status}`);

  const scimTokenRes = await jsonRequest(`/api/v1/tenants/${tenant.id}/scim/token`, adminToken, { method: "POST" });
  assert(scimTokenRes.json?.token, "SCIM token missing");
  const scimToken = scimTokenRes.json.token as string;

  const scimBase = `${baseUrl}/scim/v2/${encodeURIComponent(tenant.slug)}`;
  const scimHeaders = { Authorization: `Bearer ${scimToken}`, "Content-Type": "application/scim+json" };
  const createUser = await fetch(`${scimBase}/Users`, {
    method: "POST",
    headers: scimHeaders,
    body: JSON.stringify({
      schemas: ["urn:ietf:params:scim:schemas:core:2.0:User"],
      userName: `scim-${nonce}@example.com`,
      externalId: `scim-${nonce}`,
      displayName: "SCIM E2E User",
      emails: [{ value: `scim-${nonce}@example.com`, primary: true }],
      active: true,
    }),
  });
  const scimUser = await createUser.json();
  check("SCIM creates user", createUser.status === 201 && !!scimUser.id, `${createUser.status}`);

  const listUsers = await fetch(`${scimBase}/Users?filter=${encodeURIComponent(`userName eq "scim-${nonce}@example.com"`)}`, { headers: scimHeaders });
  const listed = await listUsers.json();
  check("SCIM filters users", listUsers.status === 200 && listed.totalResults === 1, `${listUsers.status}/${listed.totalResults}`);

  const createGroup = await fetch(`${scimBase}/Groups`, {
    method: "POST",
    headers: scimHeaders,
    body: JSON.stringify({
      displayName: `SCIM E2E ${nonce}`,
      externalId: `group-${nonce}`,
      members: [{ value: scimUser.id }],
    }),
  });
  const group = await createGroup.json();
  check("SCIM maps group", createGroup.status === 201 && group.members?.[0]?.value === scimUser.id, `${createGroup.status}`);

  if (group.id) await fetch(`${scimBase}/Groups/${group.id}`, { method: "DELETE", headers: scimHeaders });
  if (scimUser.id) await fetch(`${scimBase}/Users/${scimUser.id}`, { method: "DELETE", headers: scimHeaders });
  await jsonRequest(`/api/v1/tenants/${tenant.id}/idp/oidc`, adminToken, { method: "DELETE" });

  const failed = checks.filter((c) => !c.pass);
  console.log(`\n${checks.length - failed.length}/${checks.length} checks passed`);
  if (failed.length) Deno.exit(1);
} finally {
  if (mockServer) await mockServer.shutdown();
}
