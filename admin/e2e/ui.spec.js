import { test, expect } from '@playwright/test';

const adminRoutes = [
  ['/stats', 'Dashboard'],
  ['/tenants', 'Tenants'],
  ['/identities', 'Identities'],
  ['/system-roles', 'System Roles'],
  ['/marketplace-roles', 'Marketplace Reviewers'],
  ['/api-keys', 'API Keys'],
  ['/marketplace', 'Marketplace'],
  ['/skills', 'Skills'],
  ['/plugins', 'Plugins'],
  ['/review', 'Review'],
  ['/sessions', 'Sessions'],
  ['/audit', 'Audit'],
  ['/settings', 'Settings'],
  ['/sandboxes', 'Sandbox Containers'],
  ['/profile', 'Profile'],
  ['/my-api-keys', 'API Keys'],
  ['/org-tools', 'org tools'],
  ['/groups', 'Groups'],
  ['/organizations', 'Organizations'],
];

const userRoutes = [
  ['/user', 'Welcome'],
  ['/user/marketplace', 'Marketplace'],
  ['/user/skills', 'Skills'],
  ['/user/plugins', 'Plugins'],
  ['/user/submissions', 'Submissions'],
  ['/profile', 'Profile'],
  ['/my-api-keys', 'API Keys'],
  ['/organizations', 'Organizations'],
];

function attachErrors(page) {
  const errors = [];
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(`console: ${m.text()}`);
  });
  page.on('response', (r) => {
    if (r.status() >= 500) errors.push(`http ${r.status()}: ${r.url()}`);
  });
  return errors;
}

async function login(page, username, password) {
  await page.goto('/login');
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await page.fill('#username', username);
  await page.fill('#password', password);
  await page.click('button[type=submit]');
  await page.waitForURL(/\/(stats|user)/, { timeout: 20_000 });
}

test('admin route surface has no runtime/API failures', async ({ page }) => {
  await login(page, process.env.E2E_ADMIN_USERNAME ?? 'admin', process.env.E2E_ADMIN_PASSWORD ?? 'admin123');
  const errors = attachErrors(page);
  for (const [route, heading] of adminRoutes) {
    errors.length = 0;
    await page.goto(route, { waitUntil: 'domcontentloaded' });
    await page.waitForTimeout(900);
    await expect(page.locator('h1')).toBeVisible();
    const text = await page.locator('body').innerText();
    expect(text).not.toContain('Loading…');
    expect(errors.join('\n')).toBe('');
    const h1 = await page.locator('h1').innerText();
    expect(h1.toLowerCase()).toContain(String(heading).toLowerCase());
  }
});

test('tenant, organization, group and skill detail routes render', async ({ page }) => {
  test.setTimeout(120_000);
  await login(page, process.env.E2E_ADMIN_USERNAME ?? 'admin', process.env.E2E_ADMIN_PASSWORD ?? 'admin123');
  const errors = attachErrors(page);
  const token = await page.evaluate(() => localStorage.getItem('admin_token'));
  const headers = { Authorization: `Bearer ${token}` };

  const tenants = await (await page.request.get('/api/v1/admin/tenants', { headers })).json();
  const tenantId = tenants.data?.[0]?.id;
  expect(tenantId).toBeTruthy();
  const orgs = await (await page.request.get('/api/v1/organizations?limit=10', { headers })).json();
  const orgId = orgs.data?.[0]?.id;
  const groups = await (await page.request.get('/api/v1/admin/groups?limit=10', { headers })).json();
  const groupId = groups.data?.[0]?.id;
  const skills = await (await page.request.get('/api/v1/skills?limit=10', { headers })).json();
  const skillId = (skills.data ?? skills.skills)?.[0]?.id ?? (skills.data ?? skills.skills)?.[0]?.skill_id;

  const details = [
    [`/tenants/${tenantId}`, 'Tenant'],
    ...(orgId ? [[`/organizations/${orgId}`, 'Organization']] : []),
    ...(groupId ? [[`/groups/${groupId}`, 'Group']] : []),
    ...(skillId ? [[`/skills/${skillId}`, 'Skill']] : []),
  ];
  for (const [route, label] of details) {
    errors.length = 0;
    await page.goto(route, { waitUntil: 'commit', timeout: 20_000 });
    await page.waitForSelector('h1', { timeout: 20_000 });
    await page.waitForTimeout(600);
    const h1 = await page.locator('h1').innerText();
    expect(h1, label).toBeTruthy();
    expect(errors, route).toEqual([]);
  }
});

test('normal user route surface has no runtime/API failures', async ({ page, request }) => {
  const suffix = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
  const username = `ui${suffix}`;
  const password = `UiPass!${suffix}`;
  const adminLogin = await request.post('/api/v1/auth/login', {
    data: { username: process.env.E2E_ADMIN_USERNAME ?? 'admin', password: process.env.E2E_ADMIN_PASSWORD ?? 'admin123' },
  });
  expect(adminLogin.ok()).toBeTruthy();
  const adminToken = (await adminLogin.json()).token;
  const tenants = await (await request.get('/api/v1/admin/tenants', { headers: { Authorization: `Bearer ${adminToken}` } })).json();
  const tenantId = tenants.data?.[0]?.id;
  expect(tenantId).toBeTruthy();
  const created = await request.post('/api/v1/admin/identities', {
    headers: { Authorization: `Bearer ${adminToken}` },
    data: {
      identity_type: 'user',
      tenant_id: tenantId,
      username,
      display_name: `UI ${suffix}`,
      name: `UI ${suffix}`,
      email: `${username}@e2e.local`,
      password,
    },
  });
  expect(created.ok()).toBeTruthy();
  const userId = (await created.json()).id;

  try {
    await login(page, username, password);
    const errors = attachErrors(page);
    for (const [route, heading] of userRoutes) {
      errors.length = 0;
      await page.goto(route, { waitUntil: 'domcontentloaded' });
      await page.waitForTimeout(900);
      await expect(page.locator('h1')).toBeVisible();
      const text = await page.locator('body').innerText();
      expect(text).not.toContain('Loading…');
      expect(errors, route).toEqual([]);
      const h1 = await page.locator('h1').innerText();
      expect(h1.toLowerCase()).toContain(String(heading).toLowerCase());
    }
  } finally {
    if (userId) {
      await request.delete(`/api/v1/admin/identities/${userId}`, { headers: { Authorization: `Bearer ${adminToken}` } }).catch(() => {});
    }
  }
});
