<script>
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';
  import { addToast } from '../stores/app.js';
  import { hasPermission, isSuperAdmin, permissionStore } from '../stores/permission.js';
  import { getQuickActionsForRole, ROLE_TENANT_ADMIN } from '../config/nav-routes.js';
  import LoadingSpinner from '../components/LoadingSpinner.svelte';
  import Icon from '../components/Icon.svelte';
  import Pagination from '../components/Pagination.svelte';
  import { _ } from 'svelte-i18n';
  import { selectedTenant, selectTenant } from '../stores/tenant.js';

  export let id = null;

  let tenant = null;
  let orgs = [];
  // 租户详情里的组织块：租户下组织可能上百个，必须分页，否则把下面的 SSO 挤到很远。
  // 接口 limit 上限 100，而客户租户已有 121 个组织，所以走服务端分页而不是本地切片。
  const ORGS_PAGE_SIZE = 6;
  let orgsOffset = 0;
  let orgsQuery = '';
  let orgsTotal = 0;
  let orgsLoading = false;
  let orgsSearchTimer = null;

  async function loadOrgs(tenantId = id) {
    if (!tenantId) return;
    orgsLoading = true;
    try {
      const res = await api.listOrganizations({
        tenant_id: tenantId,
        limit: ORGS_PAGE_SIZE,
        offset: orgsOffset,
        ...(orgsQuery.trim() ? { q: orgsQuery.trim() } : {})
      });
      orgs = res.data || [];
      orgsTotal = res.total ?? orgs.length;
    } catch (e) {
      orgs = [];
      orgsTotal = 0;
    } finally {
      orgsLoading = false;
    }
  }

  function handleOrgsSearch() {
    clearTimeout(orgsSearchTimer);
    orgsSearchTimer = setTimeout(() => {
      orgsOffset = 0;
      loadOrgs();
    }, 300);
  }
  let admins = [];
  let loading = true;
  let error = '';

  // 管理员管理状态
  let showAddAdmin = false;
  let newAdminEmail = '';
  let addingAdmin = false;
  let searchResults = [];
  let searching = false;
  let removingAdminId = null;
  let addAdminMode = 'existing';
  let selectedAdminUserId = '';
  let newUserForm = { username: '', name: '', email: '', password: '' };

  let idpConfigs = [];
  let scim = { enabled: false, has_token: false, token_prefix: null };
  let savingIdp = '';
  // 同一租户只能启用一个身份源：单选标签页
  let ssoProvider = 'oidc';

  // 成员管理 / 邀请（快捷操作）
  let addRole = 'tenant_admin';
  let showMembers = false;
  let members = [];
  let membersOffset = 0;
  let membersLimit = 20;
  let membersLoading = false;
  let membersHasMore = false;
  let membersTotal = 0;
  let membersQuery = '';
  let removingMemberId = '';
  let scimBusy = false;
  let newScimToken = '';
  let oidcForm = { enabled: false, issuer: '', authorization_endpoint: '', token_endpoint: '', userinfo_endpoint: '', client_id: '', client_secret: '', redirect_uri: '', scopes: '', userinfo_root: '', subject_claim: '', email_claim: '', name_claim: '', username_claim: '' };
  let oauth2Form = { enabled: false, issuer: '', authorization_endpoint: '', token_endpoint: '', userinfo_endpoint: '', client_id: '', client_secret: '', redirect_uri: '', scopes: '', userinfo_root: '', subject_claim: '', email_claim: '', name_claim: '', username_claim: '' };
  let samlForm = { enabled: false, idp_entity_id: '', idp_sso_url: '', idp_cert: '', sp_entity_id: '', idp_certificate_configured: false };

  // Quick actions for tenant_admin
  // 超级管理员在租户页也应看到快捷操作（权限高于租户管理员），否则入口被藏掉
  $: currentRole = isSuperAdmin() || $permissionStore.tenantRoles.some(t => t.role === ROLE_TENANT_ADMIN) ? ROLE_TENANT_ADMIN : null;
  $: quickActions = currentRole ? getQuickActionsForRole(currentRole) : [];

  onMount(async () => {
    if (id) {
      await loadTenantDetail(id);
    }
  });

  async function loadTenantDetail(tenantId) {
    loading = true;
    error = '';
    try {
      // 加载租户详情
      const tenantRes = await api.getTenant(tenantId);
      tenant = tenantRes.data || tenantRes;
      if (tenant && $selectedTenant?.id !== tenant.id) {
        selectTenant(tenant);
      }

      // 加载关联组织（服务端分页：租户可能有上百个组织）
      await loadOrgs(tenantId);

      // 加载租户管理员：接口返回该租户全部角色分配（含大量 member），
      // 这里是「Tenant Admins」区块，只保留租户级管理员。
      const rolesRes = await api.listTenantRoleAssignments({ tenant_id: tenantId });
      admins = (rolesRes.data || []).filter((a) => a.role_name === 'tenant_admin');

      const [idpRes, scimRes] = await Promise.all([
        api.listIdpConfigs(tenantId),
        api.getScimConfig(tenantId)
      ]);
      idpConfigs = idpRes.data || [];
      scim = scimRes.data || scimRes || { enabled: false, has_token: false, token_prefix: null };
      hydrateIdpForms();
    } catch (e) {
      error = e.message || 'Failed to load tenant details';
      addToast(error, 'error');
    } finally {
      loading = false;
    }
  }

  function roleColor(role) {
    const c = { tenant_admin: 'bg-amber-100 text-amber-700' };
    return c[role] || 'bg-gray-100 text-gray-600';
  }

  // 搜索用户
  async function searchUsers(query) {
    if (!query.trim()) {
      searchResults = [];
      return;
    }
    searching = true;
    try {
      const res = await api.searchIdentities(query, 5);
      searchResults = res.data || res || [];
    } catch (e) {
      searchResults = [];
    } finally {
      searching = false;
    }
  }

  function handleSearchInput(e) {
    newAdminEmail = e.target.value;
    selectedAdminUserId = '';
    clearTimeout(window._adminSearchTimer);
    window._adminSearchTimer = setTimeout(() => {
      searchUsers(newAdminEmail);
    }, 300);
  }

  function selectUser(user) {
    selectedAdminUserId = user.id;
    newAdminEmail = user.email || user.username || '';
    searchResults = [];
  }

  function resetAddAdmin() {
    showAddAdmin = false;
    addAdminMode = 'existing';
    newAdminEmail = '';
    selectedAdminUserId = '';
    newUserForm = { username: '', name: '', email: '', password: '' };
    searchResults = [];
  }

  // 添加管理员
  // 快捷操作：之前三个按钮都只是占位链接（跳列表页/仪表盘），现在接真实动作
  function handleQuickAction(action) {
    if (!tenant) return;
    if (action.key === 'manage_members') {
      openMembers();
    } else if (action.key === 'invite_members') {
      openAddUser('member');
    } else if (action.key === 'view_orgs') {
      window.location.href = `/organizations?tenant=${tenant.id}`;
    }
  }

  $: membersTotalPages = Math.max(1, Math.ceil(membersTotal / membersLimit));
  $: membersPage = Math.floor(membersOffset / membersLimit) + 1;

  let membersSearchTimer = null;

  function handleMembersSearch() {
    clearTimeout(membersSearchTimer);
    membersSearchTimer = setTimeout(() => {
      membersOffset = 0;
      loadMembers();
    }, 300);
  }

  async function openMembers() {
    if (!tenant) return;
    showMembers = true;
    membersOffset = 0;
    members = [];
    await loadMembers();
  }

  async function loadMembers() {
    if (!tenant) return;
    membersLoading = true;
    try {
      const res = await api.listTenantMembers(tenant.id, {
        limit: membersLimit,
        offset: membersOffset,
        ...(membersQuery.trim() ? { q: membersQuery.trim() } : {})
      });
      const list = res.data || [];
      members = Array.isArray(list) ? list : [];
      membersTotal = res.total ?? members.length;
      membersHasMore = membersOffset + members.length < membersTotal;
    } catch (e) {
      addToast(e.message || '加载成员失败', 'error');
      members = [];
      membersHasMore = false;
    } finally {
      membersLoading = false;
    }
  }

  async function membersNext() {
    membersOffset += membersLimit;
    await loadMembers();
  }

  async function membersPrev() {
    membersOffset = Math.max(0, membersOffset - membersLimit);
    await loadMembers();
  }

  async function removeMember(member) {
    if (!tenant) return;
    removingMemberId = member.id;
    try {
      await api.revokeTenantRole(member.id, tenant.id, 'member');
      addToast('已移出租户', 'success');
      await loadMembers();
      await loadTenantDetail(tenant.id);
    } catch (e) {
      addToast(e.message || '移除失败', 'error');
    } finally {
      removingMemberId = '';
    }
  }

  function openAddUser(role) {
    addRole = role;
    resetAddAdmin();
    showAddAdmin = true;
  }

  async function handleAddAdmin() {
    if (!tenant) return;
    if (addAdminMode === 'new') {
      if (!newUserForm.username.trim() || !newUserForm.name.trim() || !newUserForm.password) return;
    } else if (!selectedAdminUserId && !newAdminEmail.trim()) {
      return;
    }
    addingAdmin = true;
    try {
      let user;
      if (addAdminMode === 'new') {
        user = await api.createIdentity({
          identity_type: 'user',
          username: newUserForm.username.trim(),
          name: newUserForm.name.trim(),
          display_name: newUserForm.name.trim(),
          email: newUserForm.email.trim() || undefined,
          password: newUserForm.password
        });
      } else if (selectedAdminUserId) {
        const res = await api.getIdentity(selectedAdminUserId);
        user = res.data || res;
      } else {
        const res = await api.searchIdentities(newAdminEmail, 5);
        const results = res.data || res || [];
        user = results.find(u => u.email === newAdminEmail) || results[0];
      }
      if (!user || !user.id) throw new Error('User not found');
      await api.assignTenantRole(user.id, tenant.id, addRole);
      addToast($_('tenants.adminAdded') || 'Administrator added', 'success');
      resetAddAdmin();
      await loadTenantDetail(tenant.id);
    } catch (e) {
      addToast(e.message || 'Failed to add administrator', 'error');
    } finally {
      addingAdmin = false;
    }
  }

  function hydrateIdpForms() {
    const byProvider = Object.fromEntries(idpConfigs.map((row) => [row.provider, row]));
    const oidc = byProvider.oidc;
    if (oidc) {
      const c = oidc.config || {};
      oidcForm = {
        enabled: !!oidc.enabled,
        issuer: c.issuer || '',
        authorization_endpoint: c.authorization_endpoint || '',
        token_endpoint: c.token_endpoint || '',
        userinfo_endpoint: c.userinfo_endpoint || '',
        client_id: c.client_id || '',
        client_secret: '',
        redirect_uri: c.redirect_uri || '',
        scopes: c.scopes || '',
        userinfo_root: c.userinfo_root || '',
        subject_claim: c.subject_claim || '',
        email_claim: c.email_claim || '',
        name_claim: c.name_claim || '',
        username_claim: c.username_claim || ''
      };
    }
    const oauth2 = byProvider.oauth2;
    if (oauth2) {
      const c = oauth2.config || {};
      oauth2Form = {
        enabled: !!oauth2.enabled,
        issuer: c.issuer || '',
        authorization_endpoint: c.authorization_endpoint || '',
        token_endpoint: c.token_endpoint || '',
        userinfo_endpoint: c.userinfo_endpoint || '',
        client_id: c.client_id || '',
        client_secret: '',
        redirect_uri: c.redirect_uri || '',
        scopes: c.scopes || '',
        userinfo_root: c.userinfo_root || '',
        subject_claim: c.subject_claim || '',
        email_claim: c.email_claim || '',
        name_claim: c.name_claim || '',
        username_claim: c.username_claim || ''
      };
    }
    const saml = byProvider.saml;
    if (saml) {
      const c = saml.config || {};
      samlForm = {
        enabled: !!saml.enabled,
        idp_entity_id: c.idp_entity_id || '',
        idp_sso_url: c.idp_sso_url || '',
        idp_cert: '',
        sp_entity_id: c.sp_entity_id || '',
        idp_certificate_configured: !!c.idp_cert
      };
    }

    // 单选标签默认停在当前启用的那个身份源上
    if (oidc?.enabled) {
      ssoProvider = 'oidc';
    } else if (oauth2?.enabled) {
      ssoProvider = 'oauth2';
    } else if (saml?.enabled) {
      ssoProvider = 'saml';
    }
  }

  function oidcPayload(form) {
    return {
      enabled: form.enabled,
      config: {
        issuer: form.issuer || undefined,
        authorization_endpoint: form.authorization_endpoint || undefined,
        token_endpoint: form.token_endpoint || undefined,
        userinfo_endpoint: form.userinfo_endpoint || undefined,
        client_id: form.client_id || undefined,
        redirect_uri: form.redirect_uri || undefined,
        scopes: form.scopes || undefined,
        userinfo_root: form.userinfo_root || undefined,
        subject_claim: form.subject_claim || undefined,
        email_claim: form.email_claim || undefined,
        name_claim: form.name_claim || undefined,
        username_claim: form.username_claim || undefined
      },
      client_secret: form.client_secret || undefined
    };
  }

  async function saveOidc(provider) {
    if (!tenant) return;
    const form = provider === 'oidc' ? oidcForm : oauth2Form;
    savingIdp = provider;
    try {
      await api.saveIdpConfig(tenant.id, provider, oidcPayload(form));
      addToast(`${provider.toUpperCase()} configuration saved`, 'success');
      form.client_secret = '';
      await refreshIdp();
    } catch (e) {
      addToast(e.message || 'Failed to save SSO configuration', 'error');
    } finally {
      savingIdp = '';
    }
  }

  async function saveSaml() {
    if (!tenant) return;
    savingIdp = 'saml';
    try {
      await api.saveIdpConfig(tenant.id, 'saml', {
        enabled: samlForm.enabled,
        config: {
          idp_entity_id: samlForm.idp_entity_id || undefined,
          idp_sso_url: samlForm.idp_sso_url || undefined,
          idp_cert: samlForm.idp_cert || undefined,
          sp_entity_id: samlForm.sp_entity_id || undefined
        }
      });
      addToast('SAML configuration saved', 'success');
      samlForm.idp_cert = '';
      await refreshIdp();
    } catch (e) {
      addToast(e.message || 'Failed to save SAML configuration', 'error');
    } finally {
      savingIdp = '';
    }
  }

  async function refreshIdp() {
    if (!tenant) return;
    const [idpRes, scimRes] = await Promise.all([
      api.listIdpConfigs(tenant.id),
      api.getScimConfig(tenant.id)
    ]);
    idpConfigs = idpRes.data || [];
    scim = scimRes.data || scimRes || scim;
    hydrateIdpForms();
  }

  async function toggleScim() {
    if (!tenant) return;
    scimBusy = true;
    try {
      const res = await api.setScimEnabled(tenant.id, !scim.enabled);
      scim = res.data || res;
      addToast(scim.enabled ? 'SCIM enabled' : 'SCIM disabled', 'success');
    } catch (e) {
      addToast(e.message || 'Failed to update SCIM', 'error');
    } finally {
      scimBusy = false;
    }
  }

  async function rotateScimToken() {
    if (!tenant || !confirm('Rotate the SCIM token? Existing tokens stop working immediately.')) return;
    scimBusy = true;
    try {
      const res = await api.rotateScimToken(tenant.id);
      newScimToken = res.token;
      await refreshIdp();
      addToast('SCIM token generated', 'success');
    } catch (e) {
      addToast(e.message || 'Failed to rotate SCIM token', 'error');
    } finally {
      scimBusy = false;
    }
  }

  // 移除管理员
  async function handleRemoveAdmin(admin) {
    const identityId = admin.identity?.id || admin.identity_id;
    if (!tenant || !identityId) return;
    const label = admin.identity?.name || admin.identity?.email || admin.identity?.username || 'this user';
    if (!confirm(`Remove ${label} as administrator?`)) return;
    removingAdminId = admin.id;
    try {
      await api.revokeTenantRole(identityId, tenant.id, 'tenant_admin');
      addToast($_('tenants.adminRemoved') || 'Administrator removed', 'success');
      await loadTenantDetail(tenant.id);
    } catch (e) {
      addToast(e.message || 'Failed to remove administrator', 'error');
    } finally {
      removingAdminId = null;
    }
  }
</script>

<div class="p-8">
  {#if quickActions.length > 0}
  <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4 mb-8">
    {#each quickActions as action (action.key)}
      <button
        type="button"
        on:click={() => handleQuickAction(action)}
        class="w-full text-left bg-white rounded-xl border border-gray-200 shadow-card p-5 flex items-center gap-4 hover:shadow-md hover:border-blue-200 transition-all group"
      >
        <div class="w-10 h-10 rounded-lg bg-amber-50 flex items-center justify-center flex-shrink-0 group-hover:bg-amber-100 transition-colors">
          <Icon name={action.icon} size="w-5 h-5" className="text-amber-600" />
        </div>
        <span class="text-sm font-semibold text-gray-700 group-hover:text-amber-600 transition-colors">
          {$_(action.labelKey)}
        </span>
      </button>
    {/each}
  </div>
  {/if}

  {#if loading}
    <LoadingSpinner />
  {:else if error}
    <div class="bg-rose-50 border border-rose-100 text-rose-600 px-5 py-4 rounded-2xl text-sm font-medium">
      {error}
    </div>
  {:else if tenant}
    <!-- Tenant Header -->
    <div class="page-header mb-8">
      <div class="flex items-center gap-4">
        <div class="w-14 h-14 rounded-xl bg-blue-600 flex items-center justify-center font-bold text-white text-xl">
          {tenant.name[0]?.toUpperCase() || '?'}
        </div>
        <div>
          <h1 class="text-[28px] font-extrabold text-gray-800 tracking-tight">{tenant.name}</h1>
          <p class="text-gray-500 text-sm mt-1">
            <span class="font-mono">{tenant.slug}</span>
            <span class="mx-2">·</span>
            <span class="px-2 py-0.5 rounded text-xs font-medium {tenant.status === 'active' ? 'bg-emerald-50 text-emerald-600' : 'bg-amber-50 text-amber-600'}">
              {tenant.status}
            </span>
          </p>
        </div>
      </div>
    </div>

    <div class="grid grid-cols-1 lg:grid-cols-2 gap-8">
      <!-- Organizations Section -->
      <div class="bg-white rounded-xl border border-gray-200 p-6 shadow-card">
        <h2 class="text-lg font-bold text-gray-800 mb-4">{$_('tenants.organizations') || 'Organizations'}</h2>
        {#if orgs.length > 0}
          <input
            type="text"
            bind:value={orgsQuery}
            on:input={handleOrgsSearch}
            placeholder="搜索组织名称"
            class="mb-3 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm bg-white"
          />
        {/if}
        {#if orgs.length === 0}
          <div class="text-center py-8 text-gray-400">
            <p>{$_('tenants.noOrganizations')}</p>
          </div>
        {:else}
          <div class="space-y-3">
            {#each orgs as org (org.id)}
              <a
                href="/organizations/{org.id}"
                class="flex items-center gap-3 p-3 rounded-lg bg-gray-50 hover:bg-gray-100 transition-colors"
              >
                <div class="w-10 h-10 rounded-lg bg-emerald-500 flex items-center justify-center text-white text-sm font-bold">
                  {org.name[0]?.toUpperCase() || '?'}
                </div>
                <div class="flex-1">
                  <p class="text-sm font-medium text-gray-800">{org.name}</p>
                  <p class="text-xs text-gray-400">{org.slug || ''}</p>
                </div>
                {#if org.my_role}
                  <span class="px-2 py-1 rounded text-xs font-medium bg-blue-50 text-blue-600">
                    {org.my_role}
                  </span>
                {/if}
                <svg class="w-4 h-4 text-gray-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7"/>
                </svg>
              </a>
            {/each}
          </div>

          {#if orgsTotal > ORGS_PAGE_SIZE}
            <Pagination
              total={orgsTotal}
              limit={ORGS_PAGE_SIZE}
              offset={orgsOffset}
              unit="个组织"
              onChange={(next) => { orgsOffset = next; loadOrgs(); }}
            />
          {/if}
        {/if}
      </div>

      <!-- Admins Section -->
      <div id="admins-card" class="bg-white rounded-xl border border-gray-200 p-6 shadow-card">
        <div class="flex items-center justify-between mb-4">
          <h2 class="text-lg font-bold text-gray-800">{$_('tenants.tenantAdmins') || 'Tenant Admins'}</h2>
          <button
            on:click={() => openAddUser('tenant_admin')}
            class="px-3 py-1.5 text-xs font-semibold text-blue-600 bg-blue-50 hover:bg-blue-100 rounded-lg transition-colors flex items-center gap-1"
          >
            <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4"/></svg>
            {$_('tenants.addAdmin')}
          </button>
        </div>


        {#if admins.length === 0}
          <div class="text-center py-8 text-gray-400">
            <p>No administrators found</p>
          </div>
        {:else}
          <div class="space-y-3">
            {#each admins as admin (admin.id)}
              <div class="flex items-center gap-3 p-3 rounded-lg bg-gray-50">
                <div class="w-10 h-10 rounded-full bg-purple-600 flex items-center justify-center text-white text-sm font-bold">
                  {(admin.identity?.name || admin.identity?.email || '?')[0]?.toUpperCase()}
                </div>
                <div class="flex-1">
                  <p class="text-sm font-medium text-gray-800">
                    {admin.identity?.name || admin.identity?.email || 'Unknown'}
                  </p>
                  <p class="text-xs text-gray-400">{admin.identity?.email || ''}</p>
                </div>
                <span class="px-2 py-1 rounded text-xs font-medium {roleColor(admin.role_name)}">
                  {admin.role_name}
                </span>
                <button
                  on:click={() => handleRemoveAdmin(admin)}
                  disabled={removingAdminId === admin.id}
                  class="p-1.5 text-gray-400 hover:text-red-500 hover:bg-red-50 rounded-lg transition-colors disabled:opacity-50"
                  title="Remove administrator"
                >
                  {#if removingAdminId === admin.id}
                    <svg class="w-4 h-4 animate-spin" fill="none" viewBox="0 0 24 24"><circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle><path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"></path></svg>
                  {:else}
                    <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
                  {/if}
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <div class="mt-8 bg-white rounded-xl border border-gray-200 p-6 shadow-card">
      <div class="flex items-center justify-between mb-5">
        <div>
          <h2 class="text-lg font-bold text-gray-800">{$_('tenants.sso.title')}</h2>
          <p class="text-sm text-gray-500 mt-1">{$_('tenants.sso.subtitle')}</p>
        </div>
        <div class="flex gap-1 bg-gray-100 p-1 rounded-xl">
          {#each [{ key: 'oidc', label: 'OIDC' }, { key: 'oauth2', label: 'OAuth2' }, { key: 'saml', label: 'SAML' }] as tab (tab.key)}
            {@const active =
              (tab.key === 'oidc' && oidcForm.enabled) ||
              (tab.key === 'oauth2' && oauth2Form.enabled) ||
              (tab.key === 'saml' && samlForm.enabled)}
            <button
              type="button"
              on:click={() => (ssoProvider = tab.key)}
              class="px-3 py-1.5 rounded-lg text-xs font-semibold transition-colors {ssoProvider === tab.key ? 'bg-white text-blue-600 shadow-sm' : 'text-gray-500 hover:text-gray-700'}"
            >
              {tab.label}
              {#if active}
                <span class="ml-1 inline-block w-1.5 h-1.5 rounded-full bg-emerald-500 align-middle"></span>
              {/if}
            </button>
          {/each}
        </div>
      </div>

      <p class="text-xs text-gray-500 mb-4">
        {$_('tenants.sso.hint')}
      </p>

      <div class="grid grid-cols-1 gap-6">
        {#each [{ key: 'oidc', title: $_('tenants.sso.providerOidc'), form: oidcForm }, { key: 'oauth2', title: $_('tenants.sso.providerOauth2'), form: oauth2Form }] as provider (provider.key)}
          {#if ssoProvider === provider.key}
          <div class="border border-gray-200 rounded-xl p-4">
            <div class="flex items-center justify-between mb-3">
              <h3 class="text-sm font-bold text-gray-700">{provider.title}</h3>
              <label class="flex items-center gap-2 text-xs font-medium text-gray-500">
                <input type="checkbox" bind:checked={provider.form.enabled} class="rounded border-gray-300" />
                {$_('tenants.sso.enabled')}
              </label>
            </div>
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label class="text-xs font-semibold text-gray-600 sm:col-span-2">{$_('tenants.sso.issuer')}
                <input bind:value={provider.form.issuer} placeholder="https://idp.example.com" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.authorizationEndpoint')}
                <input bind:value={provider.form.authorization_endpoint} placeholder={$_('tenants.sso.phOptionalDiscovery')} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.tokenEndpoint')}
                <input bind:value={provider.form.token_endpoint} placeholder={$_('tenants.sso.phOptionalDiscovery')} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.userinfoEndpoint')}
                <input bind:value={provider.form.userinfo_endpoint} placeholder={$_('tenants.sso.phUserinfoOptional')} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.clientId')}
                <input bind:value={provider.form.client_id} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.clientSecret')}
                <input type="password" bind:value={provider.form.client_secret} placeholder={$_('tenants.sso.phSecretKeep')} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600 sm:col-span-2">{$_('tenants.sso.callbackUrl')}
                <input bind:value={provider.form.redirect_uri} placeholder={`${window.location.origin}/api/v1/auth/sso/${provider.key}/callback`} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600 sm:col-span-2">{$_('tenants.sso.scopes')}
                <input bind:value={provider.form.scopes} placeholder={$_('tenants.sso.phScopes')} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600 sm:col-span-2">{$_('tenants.sso.userinfoRoot')}
                <input bind:value={provider.form.userinfo_root} placeholder={$_('tenants.sso.phUserinfoRoot')} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.subjectClaim')}
                <input bind:value={provider.form.subject_claim} placeholder="sub" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.emailClaim')}
                <input bind:value={provider.form.email_claim} placeholder="email" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.nameClaim')}
                <input bind:value={provider.form.name_claim} placeholder="name" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
              <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.usernameClaim')}
                <input bind:value={provider.form.username_claim} placeholder="preferred_username" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
              </label>
            </div>
            <div class="flex justify-end mt-3">
              <button on:click={() => saveOidc(provider.key)} disabled={savingIdp === provider.key} class="px-3 py-1.5 text-xs font-semibold text-white bg-blue-600 hover:bg-blue-700 rounded-lg disabled:opacity-50">
                {savingIdp === provider.key ? $_('tenants.sso.saving') : $_('tenants.sso.save')}
              </button>
            </div>
          </div>
          {/if}
        {/each}

        {#if ssoProvider === 'saml'}
        <div class="border border-gray-200 rounded-xl p-4">
          <div class="flex items-center justify-between mb-3">
            <h3 class="text-sm font-bold text-gray-700">SAML 2.0</h3>
            <label class="flex items-center gap-2 text-xs font-medium text-gray-500">
              <input type="checkbox" bind:checked={samlForm.enabled} class="rounded border-gray-300" />
              {$_('tenants.sso.enabled')}
            </label>
          </div>
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.idpEntityId')}
              <input bind:value={samlForm.idp_entity_id} placeholder="https://idp.example.com/metadata" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
            </label>
            <label class="text-xs font-semibold text-gray-600">{$_('tenants.sso.idpSsoUrl')}
              <input bind:value={samlForm.idp_sso_url} placeholder="https://idp.example.com/sso" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
            </label>
            <label class="text-xs font-semibold text-gray-600 sm:col-span-2">{$_('tenants.sso.spEntityId')}
              <input bind:value={samlForm.sp_entity_id} placeholder="Leave blank to use metadata URL" class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-sm font-normal bg-white" />
            </label>
            <label class="text-xs font-semibold text-gray-600 sm:col-span-2">{$_('tenants.sso.idpCert')}
              <textarea bind:value={samlForm.idp_cert} rows="3" placeholder={$_('tenants.sso.phCertKeep')} class="mt-1 w-full px-3 py-2 border border-gray-200 rounded-lg text-xs font-mono bg-white"></textarea>
            </label>
          </div>
          <div class="flex items-center justify-between mt-3">
            <a href={`/api/v1/auth/sso/saml/${tenant.slug}/metadata`} target="_blank" rel="noreferrer" class="text-xs font-semibold text-blue-600 hover:underline">{$_('tenants.sso.spMetadata')}</a>
            <button on:click={saveSaml} disabled={savingIdp === 'saml'} class="px-3 py-1.5 text-xs font-semibold text-white bg-blue-600 hover:bg-blue-700 rounded-lg disabled:opacity-50">
              {savingIdp === 'saml' ? $_('tenants.sso.saving') : $_('tenants.sso.save')}
            </button>
          </div>
        </div>
        {/if}

        <div class="border border-gray-200 rounded-xl p-4">
          <div class="flex items-center justify-between mb-3">
            <h3 class="text-sm font-bold text-gray-700">{$_('tenants.sso.scimTitle')}</h3>
            <button on:click={toggleScim} disabled={scimBusy} class="px-3 py-1.5 text-xs font-semibold rounded-lg {scim.enabled ? 'bg-rose-50 text-rose-600' : 'bg-emerald-50 text-emerald-600'} disabled:opacity-50">
              {scim.enabled ? $_('tenants.sso.disable') : $_('tenants.sso.enable')}
            </button>
          </div>
          <p class="text-xs text-gray-500 mb-3">{$_('tenants.sso.baseUrl')}</p>
          <code class="block text-xs text-gray-700 bg-gray-50 border border-gray-200 rounded-lg px-3 py-2 mb-3 break-all">{window.location.origin}/scim/v2/{tenant.slug}</code>
          <div class="flex items-center justify-between text-xs">
            <span class="text-gray-500">{$_('tenants.sso.tokenLabel')}: {scim.has_token ? scim.token_prefix + '…' : $_('tenants.sso.notGenerated')}</span>
            <button on:click={rotateScimToken} disabled={scimBusy} class="font-semibold text-blue-600 hover:underline disabled:opacity-50">{$_('tenants.sso.rotateToken')}</button>
          </div>
          {#if newScimToken}
            <div class="mt-3 p-3 bg-amber-50 border border-amber-200 rounded-lg">
              <p class="text-xs font-semibold text-amber-700 mb-1">{$_('tenants.sso.tokenOnce')}</p>
              <code class="block text-xs font-mono break-all">{newScimToken}</code>
            </div>
          {/if}
        </div>
      </div>
    </div>
  {/if}
</div>

{#if showMembers}
  <div
    class="fixed inset-0 bg-black/40 flex items-center justify-center z-50 modal-overlay"
    on:click={() => (showMembers = false)}
    on:keydown={(e) => e.key === 'Escape' && (showMembers = false)}
    role="dialog"
    aria-modal="true"
  >
    <div
      class="bg-white rounded-2xl p-6 w-full max-w-2xl shadow-elevated-lg border border-gray-200 modal-content max-h-[90vh] overflow-y-auto"
      on:click|stopPropagation
      role="document"
    >
      <div class="flex items-center justify-between mb-4">
        <h2 class="text-lg font-bold text-gray-800">成员管理</h2>
        <button on:click={() => (showMembers = false)} class="text-gray-400 hover:text-gray-600 text-lg leading-none">×</button>
      </div>

      <div class="mb-3">
        <input
          type="text"
          bind:value={membersQuery}
          on:input={handleMembersSearch}
          placeholder="搜索姓名 / 邮箱"
          class="w-full px-3 py-2 border border-gray-200 rounded-lg text-sm bg-white"
        />
      </div>

      {#if membersLoading}
        <p class="text-sm text-gray-400 py-8 text-center">加载中…</p>
      {:else if members.length === 0}
        <p class="text-sm text-gray-400 py-8 text-center">暂无成员</p>
      {:else}
        <div class="space-y-2 max-h-[52vh] overflow-y-auto pr-1">
          {#each members as m (m.id)}
            <div class="flex items-center gap-3 p-2.5 rounded-lg bg-gray-50">
              <div class="w-8 h-8 rounded-full bg-gray-400 flex items-center justify-center text-white text-xs font-bold flex-shrink-0">
                {(m.name || m.username || '?')[0]?.toUpperCase()}
              </div>
              <div class="flex-1 min-w-0">
                <p class="text-sm font-medium text-gray-800 truncate">{m.name || m.username}</p>
                <p class="text-xs text-gray-400 truncate">{m.email || m.username}</p>
              </div>
              <span class="px-2 py-0.5 rounded text-[11px] bg-gray-200 text-gray-600 flex-shrink-0">{m.status}</span>
              <button
                on:click={() => removeMember(m)}
                disabled={removingMemberId === m.id}
                class="px-2 py-1 text-[11px] font-semibold text-rose-600 bg-rose-50 hover:bg-rose-100 rounded flex-shrink-0 disabled:opacity-40"
              >
                {removingMemberId === m.id ? '移除中…' : '移除'}
              </button>
            </div>
          {/each}
        </div>
      {/if}

      <div class="flex items-center justify-between mt-4 pt-3 border-t border-gray-100">
        <span class="text-xs text-gray-500">
          共 {membersTotal} 位{membersQuery.trim() ? '（已筛选）' : ''}
        </span>
        <div class="flex items-center gap-1.5">
          <button
            on:click={membersPrev}
            disabled={membersOffset === 0 || membersLoading}
            class="inline-flex items-center gap-1 px-3 py-1.5 text-xs font-semibold rounded-lg border border-gray-200 text-gray-600 bg-white transition-colors hover:bg-gray-50 hover:text-gray-900 hover:border-gray-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-white"
          >
            <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
            </svg>
            上一页
          </button>
          <span class="min-w-[84px] text-center text-xs font-medium text-gray-500 tabular-nums">
            {membersPage} / {membersTotalPages} 页
          </span>
          <button
            on:click={membersNext}
            disabled={!membersHasMore || membersLoading}
            class="inline-flex items-center gap-1 px-3 py-1.5 text-xs font-semibold rounded-lg border border-gray-200 text-gray-600 bg-white transition-colors hover:bg-gray-50 hover:text-gray-900 hover:border-gray-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-white"
          >
            下一页
            <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
            </svg>
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}

{#if showAddAdmin}
  <div
    class="fixed inset-0 bg-black/40 flex items-center justify-center z-50 modal-overlay"
    on:click={resetAddAdmin}
    on:keydown={(e) => e.key === 'Escape' && resetAddAdmin()}
    role="dialog"
    aria-modal="true"
  >
    <div
      class="bg-white rounded-2xl p-6 w-full max-w-lg shadow-elevated-lg border border-gray-200 modal-content"
      on:click|stopPropagation
      role="document"
    >
      <div class="flex items-center justify-between mb-4">
        <h2 class="text-lg font-bold text-gray-800">{addRole === 'tenant_admin' ? '添加租户管理员' : '邀请成员'}</h2>
        <button on:click={resetAddAdmin} class="text-gray-400 hover:text-gray-600 text-lg leading-none">×</button>
      </div>
          <div class="mb-4 p-4 bg-blue-50 rounded-xl border border-blue-100">
            <div class="flex gap-2 mb-3">
              <button type="button" on:click={() => addAdminMode = 'existing'}
                class="px-3 py-1.5 text-xs font-semibold rounded-lg {addAdminMode === 'existing' ? 'bg-blue-600 text-white' : 'bg-white text-gray-600 border border-gray-200'}">
                {$_('tenants.existingUser') || 'Existing user'}
              </button>
              <button type="button" on:click={() => addAdminMode = 'new'}
                class="px-3 py-1.5 text-xs font-semibold rounded-lg {addAdminMode === 'new' ? 'bg-blue-600 text-white' : 'bg-white text-gray-600 border border-gray-200'}">
                {$_('tenants.newUser') || 'Create user'}
              </button>
              <select
                bind:value={addRole}
                class="ml-auto px-2 py-1.5 text-xs border border-gray-200 rounded-lg bg-white text-gray-700"
                title="加入后的租户角色"
              >
                <option value="member">member（普通成员）</option>
                <option value="tenant_admin">tenant_admin（租户管理员）</option>
              </select>
            </div>
            {#if addAdminMode === 'existing'}
              <div class="mb-2">
                <label for="new-admin-email" class="block text-xs font-semibold text-gray-600 mb-1.5">
                  {$_('tenants.adminEmail') || 'Administrator Email'}
                </label>
                <input
                  id="new-admin-email"
                  type="email"
                  value={newAdminEmail}
                  on:input={handleSearchInput}
                  placeholder="admin@example.com"
                  class="w-full px-3 py-2 border border-gray-200 rounded-lg text-sm bg-white"
                />
                {#if searchResults.length > 0}
                  <div class="mt-1 bg-white border border-gray-200 rounded-lg shadow-lg overflow-hidden">
                    {#each searchResults as user (user.id)}
                      <button
                        type="button"
                        class="w-full text-left px-3 py-2 hover:bg-blue-50 transition-colors border-b border-gray-100 last:border-b-0 text-sm"
                        on:click={() => selectUser(user)}
                      >
                        <p class="font-medium text-gray-800">{user.name || user.username || 'Unknown'}</p>
                        <p class="text-xs text-gray-400">{user.email || user.username || ''}</p>
                      </button>
                    {/each}
                  </div>
                {/if}
                {#if searching}
                  <p class="mt-1 text-xs text-gray-400">{$_('common.loading')}</p>
                {/if}
              </div>
            {:else}
              <div class="space-y-2">
                <input type="text" bind:value={newUserForm.username} placeholder={$_('tenants.username') || 'Username'} class="w-full px-3 py-2 border border-gray-200 rounded-lg text-sm bg-white" />
                <input type="text" bind:value={newUserForm.name} placeholder={$_('tenants.displayName') || 'Display name'} class="w-full px-3 py-2 border border-gray-200 rounded-lg text-sm bg-white" />
                <input type="email" bind:value={newUserForm.email} placeholder={$_('tenants.emailOptional') || 'Email (optional)'} class="w-full px-3 py-2 border border-gray-200 rounded-lg text-sm bg-white" />
                <input type="password" bind:value={newUserForm.password} placeholder={$_('tenants.password') || 'Password'} class="w-full px-3 py-2 border border-gray-200 rounded-lg text-sm bg-white" />
              </div>
            {/if}
            <div class="flex gap-2 justify-end mt-3">
              <button
                on:click={resetAddAdmin}
                class="px-3 py-1.5 text-xs font-medium text-gray-500 hover:text-gray-700"
              >
                {$_('common.cancel') || 'Cancel'}
              </button>
              <button
                on:click={handleAddAdmin}
                disabled={addingAdmin || (addAdminMode === 'existing' ? (!selectedAdminUserId && !newAdminEmail.trim()) : (!newUserForm.username.trim() || !newUserForm.name.trim() || !newUserForm.password))}
                class="px-3 py-1.5 text-xs font-semibold text-white bg-blue-600 hover:bg-blue-700 rounded-lg disabled:opacity-50 disabled:cursor-not-allowed"
              >
                {addingAdmin ? $_('common.loading') : (addAdminMode === 'new' ? ($_('tenants.createAndAdd') || 'Create & add') : ($_('common.add') || 'Add'))}
              </button>
            </div>
          </div>
    </div>
  </div>
{/if}
