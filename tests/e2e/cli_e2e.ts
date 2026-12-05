#!/usr/bin/env -S deno run --allow-run --allow-net --allow-env --allow-read --allow-write
/**
 * Terminal CLI E2E. Requires a running server and the seeded admin.
 *
 *   deno run --allow-run --allow-net --allow-env --allow-read --allow-write \
 *     tests/e2e/cli_e2e.ts
 */

const baseUrl = (Deno.env.get("E2E_BASE_URL") ?? "http://127.0.0.1:8080").replace(/\/+$/, "");
const cli = Deno.env.get("CLI_BIN") ?? (Deno.build.os === "windows" ? "target/debug/skillgarden.exe" : "target/debug/skillgarden");
const nonce = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
const temp = await Deno.makeTempDir({ prefix: "skillgarden-cli-" });

function assert(value: unknown, message: string): asserts value {
  if (!value) throw new Error(message);
}

async function api(path: string, token: string | null, init: RequestInit = {}) {
  const headers = new Headers(init.headers);
  headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const res = await fetch(`${baseUrl}${path}`, { ...init, headers });
  const text = await res.text();
  let json: any = null;
  try { json = text ? JSON.parse(text) : null; } catch { /* text response */ }
  return { status: res.status, json, text };
}

async function run(args: string[]) {
  const out = await new Deno.Command(cli, {
    args,
    stdout: "piped",
    stderr: "piped",
  }).output();
  return {
    code: out.code,
    stdout: new TextDecoder().decode(out.stdout),
    stderr: new TextDecoder().decode(out.stderr),
  };
}

let skillId = "";
let keyId = "";
let adminToken = "";
const checks: { name: string; pass: boolean; detail: string }[] = [];
function check(name: string, pass: boolean, detail = "") {
  checks.push({ name, pass, detail });
  console.log(`${pass ? "PASS" : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`);
}

try {
  const login = await api("/api/v1/auth/login", null, {
    method: "POST",
    body: JSON.stringify({ username: Deno.env.get("E2E_ADMIN_USERNAME") ?? "admin", password: Deno.env.get("E2E_ADMIN_PASSWORD") ?? "admin123" }),
  });
  assert(login.json?.token, `admin login failed: ${login.status} ${login.text}`);
  adminToken = login.json.token as string;

  const created = await api("/api/v1/skills", adminToken, {
    method: "POST",
    body: JSON.stringify({
      name: `cli-smoke-${nonce}`,
      description: "CLI terminal smoke fixture",
      tags: ["e2e", "cli"],
      content: `# CLI Smoke\n\nfixture-${nonce}\n`,
      version: "1.0.0",
      owner_type: "user",
      visibility: "private",
    }),
  });
  assert(created.status === 201 && created.json?.skill_id, `skill create failed: ${created.status} ${created.text}`);
  skillId = created.json.skill_id as string;

  const key = await api("/api/v1/api-keys", adminToken, {
    method: "POST",
    body: JSON.stringify({ name: `cli-${nonce}`, scopes: ["skills:read"], rate_limit: 100 }),
  });
  assert(key.status === 201 && key.json?.key, `api key create failed: ${key.status} ${key.text}`);
  keyId = key.json.id as string;
  const readKey = key.json.key as string;

  const base = ["--server", baseUrl, "--token", readKey];
  const who = await run([...base, "whoami"]);
  check("whoami succeeds", who.code === 0 && who.stdout.includes("API Key"), `${who.code}`);

  const list = await run([...base, "list", "--page-size", "50"]);
  check("list succeeds", list.code === 0 && list.stdout.includes(skillId), `${list.code}`);

  const info = await run([...base, "info", skillId]);
  check("info succeeds", info.code === 0 && info.stdout.includes("CLI Smoke"), `${info.code}`);

  const installDir = `${temp}/skills`;
  const install = await run([...base, "install", skillId, "--dir", installDir]);
  const skillFile = `${installDir}/SKILL.md`;
  let content = "";
  try { content = await Deno.readTextFile(skillFile); } catch { /* checked below */ }
  check("install succeeds", install.code === 0, `${install.code} ${install.stderr.slice(0, 120)}`);
  check("install extracts SKILL.md", content.includes(`fixture-${nonce}`), content.slice(0, 80));

  const secondInstall = await run([...base, "install", skillId, "--dir", installDir]);
  check("install is idempotent for same version", secondInstall.code === 0, `${secondInstall.code}`);

  const writeOnly = await api("/api/v1/api-keys", adminToken, {
    method: "POST",
    body: JSON.stringify({ name: `cli-write-${nonce}`, scopes: ["skills:write"] }),
  });
  const writeKey = writeOnly.json?.key as string;
  if (writeOnly.json?.id) {
    const denied = await run(["--server", baseUrl, "--token", writeKey, "list"]);
    check("read-less key is denied", denied.code !== 0, `${denied.code}`);
    await api(`/api/v1/api-keys/${writeOnly.json.id}`, adminToken, { method: "DELETE" });
  }

  const failed = checks.filter((c) => !c.pass);
  console.log(`\n${checks.length - failed.length}/${checks.length} checks passed`);
  if (failed.length) Deno.exit(1);
} finally {
  if (keyId && adminToken) await api(`/api/v1/api-keys/${keyId}`, adminToken, { method: "DELETE" });
  if (skillId && adminToken) await api(`/api/v1/skills/${skillId}`, adminToken, { method: "DELETE" });
  await Deno.remove(temp, { recursive: true }).catch(() => {});
}
