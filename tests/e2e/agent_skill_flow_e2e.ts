#!/usr/bin/env -S deno run --allow-net --allow-env --allow-read --allow-write --allow-run
/**
 * Full agent -> published skill -> install -> evaluate flow over MCP.
 *
 *   deno run --allow-net --allow-env --allow-read --allow-write --allow-run \
 *     tests/e2e/agent_skill_flow_e2e.ts
 */

const baseUrl = (Deno.env.get("E2E_BASE_URL") ?? "http://127.0.0.1:8080").replace(/\/+$/, "");
const nonce = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
const temp = await Deno.makeTempDir({ prefix: "skillgarden-flow-" });
const checks: { name: string; pass: boolean; detail: string }[] = [];
let skillId = "";
let extraSkillId = "";
let keyId = "";
let adminToken = "";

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
async function mcp(token: string, tool: string, args: Record<string, unknown>) {
  const res = await req("/mcp", token, {
    method: "POST",
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: tool, arguments: args } }),
  });
  const content = res.json?.result?.content?.[0]?.text;
  let data: any = null;
  try { data = content ? JSON.parse(content) : null; } catch { /* raw */ }
  return { status: res.status, json: res.json, data, text: res.text };
}

try {
  const login = await req("/api/v1/auth/login", null, {
    method: "POST",
    body: JSON.stringify({ username: Deno.env.get("E2E_ADMIN_USERNAME") ?? "admin", password: Deno.env.get("E2E_ADMIN_PASSWORD") ?? "admin123" }),
  });
  assert(login.json?.token, `admin login failed: ${login.status} ${login.text}`);
  adminToken = login.json.token as string;

  const skillName = `flow-${nonce}`;
  const created = await req("/api/v1/skills", adminToken, {
    method: "POST",
    body: JSON.stringify({
      name: skillName,
      description: "P2 deterministic flow fixture",
      tags: ["e2e", "flow"],
      content: `# Flow Fixture\n\nflow-${nonce}\n`,
      version: "1.0.0",
      owner_type: "user",
      visibility: "private",
    }),
  });
  assert(created.status === 201 && created.json?.skill_id, `skill create failed: ${created.status} ${created.text}`);
  skillId = created.json.skill_id as string;

  const published = await req(`/api/v1/admin/skills/${skillId}/publish`, adminToken, { method: "POST" });
  check("publish skill", published.status === 200, `${published.status}`);

  const key = await req("/api/v1/api-keys", adminToken, {
    method: "POST",
    body: JSON.stringify({ name: `flow-${nonce}`, scopes: ["skills:read"], rate_limit: 1000 }),
  });
  assert(key.status === 201 && key.json?.key, `api key failed: ${key.status} ${key.text}`);
  keyId = key.json.id as string;
  const agentKey = key.json.key as string;

  const search = await mcp(agentKey, "skills.search", { query: `flow-${nonce}`, limit: 10 });
  const searchItems = Array.isArray(search.data) ? search.data : [];
  check("MCP search finds published skill", searchItems.some((item: any) => item.skill_id === skillId), `${searchItems.length} result(s)`);

  const info = await mcp(agentKey, "skills.info", { skill_id: skillId });
  check("MCP info returns skill", info.data?.id === skillId || info.data?.skill?.id === skillId, `${info.status}`);

  const install = await mcp(agentKey, "skills.install", { skill_id: skillId });
  const downloadUrl = install.data?.download_url as string | undefined;
  check("MCP install returns download URL", !!downloadUrl, install.data?.name ?? "");

  if (downloadUrl) {
    const tarball = await fetch(new URL(downloadUrl, baseUrl));
    const bytes = new Uint8Array(await tarball.arrayBuffer());
    const archive = `${temp}/skill.tar.gz`;
    await Deno.writeFile(archive, bytes);
    const extract = `${temp}/extract`;
    await Deno.mkdir(extract, { recursive: true });
    const untar = await new Deno.Command("tar", { args: ["-xzf", "skill.tar.gz"], cwd: temp }).output();
    let content = "";
    try { content = await Deno.readTextFile(`${temp}/SKILL.md`); } catch { /* checked below */ }
    check("install tarball downloads", tarball.status === 200 && bytes.length > 0, `${tarball.status}/${bytes.length}`);
    check("install tarball extracts SKILL.md", untar.success && content.includes(`flow-${nonce}`), `${untar.code} ${new TextDecoder().decode(untar.stderr).slice(0,120)} ${content.slice(0, 60)}`);
  }

  const afterInstall = await req(`/api/v1/skills/${skillId}`, adminToken);
  const installedCount = afterInstall.json?.metadata?.install_count ?? afterInstall.json?.install_count ?? afterInstall.json?.data?.install_count;
  check("install increments count", afterInstall.status === 200 && Number(installedCount) >= 1, `${afterInstall.status}/${installedCount}`);

  const evaluation = await mcp(agentKey, "evaluate_skill", { skill_id: skillId, success: true, duration_ms: 42, tags: ["reliable", "fast"] });
  check("MCP evaluation accepted", evaluation.status === 200 && !!evaluation.data && !evaluation.data?.error, evaluation.text.slice(0, 100));

  const stats = await mcp(agentKey, "skills.stats", { skill_id: skillId });
  check("stats reflect evaluation", stats.status === 200 && Number(stats.data?.total_evaluations) >= 1, `${stats.data?.total_evaluations}`);

  const v2 = await req("/api/v1/skills", adminToken, {
    method: "POST",
    body: JSON.stringify({
      name: skillName,
      description: "P2 deterministic flow fixture v2",
      tags: ["e2e", "flow"],
      content: `# Flow Fixture v2\n\nflow-${nonce}-v2\n`,
      version: "2.0.0",
      owner_type: "user",
      visibility: "private",
    }),
  });
  extraSkillId = v2.json?.skill_id ?? "";
  if (extraSkillId) await req(`/api/v1/admin/skills/${extraSkillId}/publish`, adminToken, { method: "POST" });
  const versions = await mcp(agentKey, "skills.versions", { name: skillName });
  const versionItems = Array.isArray(versions.data) ? versions.data : [];
  check("version update is discoverable", versionItems.some((v: any) => v.version === "2.0.0"), `${versionItems.length} version(s)`);

  const audit = await req("/api/v1/admin/audit-logs?limit=100", adminToken);
  const auditText = JSON.stringify(audit.json ?? "");
  check("audit surface responds", audit.status === 200 && auditText.length > 2, `${audit.status}`);

  const failed = checks.filter((c) => !c.pass);
  console.log(`\n${checks.length - failed.length}/${checks.length} checks passed`);
  if (failed.length) Deno.exit(1);
} finally {
  if (keyId && adminToken) await req(`/api/v1/api-keys/${keyId}`, adminToken, { method: "DELETE" }).catch(() => {});
  if (skillId && adminToken) await req(`/api/v1/skills/${skillId}`, adminToken, { method: "DELETE" }).catch(() => {});
  if (extraSkillId && adminToken) await req(`/api/v1/skills/${extraSkillId}`, adminToken, { method: "DELETE" }).catch(() => {});
  await Deno.remove(temp, { recursive: true }).catch(() => {});
}
