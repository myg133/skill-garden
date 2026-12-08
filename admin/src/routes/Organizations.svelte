<script>
  import { onMount } from 'svelte';
  import { Link } from 'svelte-routing';
  import { _ } from 'svelte-i18n';
  import { api } from '../lib/api.js';
  import { addToast } from '../stores/app.js';
  import { hasPermission, hasSystemRole, permissionStore } from '../stores/permission.js';
  import { ACTIONS } from '../config/actions.js';
  import LoadingSpinner from '../components/LoadingSpinner.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import { selectedTenant } from '../stores/tenant.js';

  const ACT = ACTIONS.Organizations;
  let organizations = [];
  let searchQuery = '';
  let searchTimer = null;
  let orgTotal = 0;
  let orgOffset = 0;
  const orgLimit = 20;
  $: orgTotalPages = Math.max(1, Math.ceil(orgTotal / orgLimit));
  $: orgPage = Math.floor(orgOffset / orgLimit) + 1;
  let tenants = [];
  let tenantFilter = '';
  let loading = true;
  let error = '';
  let showCreateModal = false;
  let newOrgName = '';
  let newOrgTenantId = '';
  let creating = false;
  let mounted = false;
  let lastTenantId = null;

  // 角色判断
  $: isSystemAdmin = hasSystemRole('super_admin') || hasSystemRole('marketplace_admin');
  $: isTenantAdmin = ($permissionStore.tenantRoles || []).some(t => t.role === 'tenant_admin');
  $: isOrgOnlyUser = !isSystemAdmin && !isTenantAdmin && ($permissionStore.orgRoles || []).length > 0;
  $: canManageTenants = isSystemAdmin || isTenantAdmin;

  function orgRoleColor(role) {
    const c = { owner: 'bg-amber-100 text-amber-700', admin: 'bg-blue-100 text-blue-700', reviewer: 'bg-purple-100 text-purple-700', developer: 'bg-emerald-100 text-emerald-700', member: 'bg-gray-100 text-gray-600' };
    return c[role] || 'bg-gray-100 text-gray-600';
  }

  $: {
    const tenantId = $selectedTenant?.id || '';
    if (tenantId !== lastTenantId) {
      lastTenantId = tenantId;
      tenantFilter = tenantId;
      if (mounted) loadOrganizations();
    }
  }

  onMount(async () => {
    // 支持从租户页「查看组织」跳转过来：/organizations?tenant=<id>
    const urlTenant = new URLSearchParams(window.location.search).get('tenant');
    if (urlTenant) {
      tenantFilter = urlTenant;
      // 占住 lastTenantId，避免下面的响应式块用全局选择器把它覆盖掉
      lastTenantId = urlTenant;
    }

    if (canManageTenants) {
      await Promise.all([loadOrganizations(), loadTenants()]);
      // 租户管理员没有「所有租户」视角：若还没有过滤值，收敛到自己的租户
      if (!isSystemAdmin && !tenantFilter && tenants.length > 0) {
        tenantFilter = tenants[0].id;
        await loadOrganizations();
      }
    } else {
      await loadOrganizations();
    }
  });

  async function loadTenants() {
    if (!canManageTenants) return;
    try {
      const res = await api.listTenants({ limit: 100 });
      tenants = res.data || [];
    } catch (e) {
      // 静默失败
    }
  }

  onMount(() => { mounted = true; });

  async function loadOrganizations() {
    loading = true;
    error = '';
    try {
      const params = { limit: orgLimit, offset: orgOffset };
      if (tenantFilter) params.tenant_id = tenantFilter;
      if (searchQuery.trim()) params.q = searchQuery.trim();
      const res = await api.listOrganizations(params);
      organizations = res.data || [];
      orgTotal = res.total ?? organizations.length;
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  function getTenantName(org) {
    return org.tenant_name || (org.tenant_id ? org.tenant_id.substring(0, 8) : '-');
  }

  function handleClearFilter() {
    tenantFilter = '';
    orgOffset = 0;
    loadOrganizations();
  }

  function handleSearch() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      orgOffset = 0;
      loadOrganizations();
    }, 300);
  }

  function orgPrev() {
    orgOffset = Math.max(0, orgOffset - orgLimit);
    loadOrganizations();
  }

  function orgNext() {
    orgOffset += orgLimit;
    loadOrganizations();
  }

  function openCreateModal() {
    newOrgName = '';
    // 默认带上当前租户，避免误建「无租户」组织
    newOrgTenantId = $selectedTenant?.id || tenants[0]?.id || '';
    showCreateModal = true;
  }

  async function handleCreate() {
    if (!newOrgName.trim()) return;
    if (!isSystemAdmin && !newOrgTenantId) {
      addToast($_('organizations.tenantRequired') || 'Select a tenant first', 'error');
      return;
    }
    creating = true;
    try {
      await api.createOrganization({
        name: newOrgName,
        tenant_id: newOrgTenantId || null
      });
      newOrgName = '';
      newOrgTenantId = '';
      showCreateModal = false;
      addToast($_('organizations.organizationCreated'), 'success');
      await loadOrganizations();
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      creating = false;
    }
  }

  async function handleDelete(id) {
    if (!confirm($_('organizations.deleteOrganization'))) return;
    try {
      await api.deleteOrganization(id);
      addToast($_('organizations.organizationDeleted'), 'success');
      await loadOrganizations();
    } catch (e) {
      addToast(e.message, 'error');
    }
  }
</script>

<div class="p-8">
  <div class="page-header">
    <div class="flex items-center justify-between">
      <div>
        <h1 class="text-[28px] font-extrabold text-gray-800 tracking-tight">{$_('organizations.title')}</h1>
        <p class="text-gray-500 text-sm mt-1.5 font-medium">
          {#if isSystemAdmin}
            {$_('organizations.manageAll')}
          {:else if isTenantAdmin}
            {$_('organizations.manageTenant')}
          {:else}
            {$_('organizations.yourOrgs')}
          {/if}
        </p>
      </div>
      <div class="flex items-center gap-3">
        {#if canManageTenants}
        {#if !isSystemAdmin && tenants.length <= 1}
          <!-- 租户管理员只属于一个租户：没有「跨租户」这个概念，直接展示固定值 -->
          <span class="px-4 py-2.5 bg-white border border-gray-200 rounded-xl text-sm font-medium text-gray-600">
            {tenants[0]?.name || $_('common.allTenants')}
          </span>
        {:else}
        <select
          bind:value={tenantFilter}
          on:change={() => { orgOffset = 0; loadOrganizations(); }}
          aria-label="Filter by tenant"
          class="px-4 py-2.5 bg-white border border-gray-200 rounded-xl text-sm text-gray-700 focus:outline-none focus:ring-2 focus:ring-brand-500/30 cursor-pointer"
        >
          {#if isSystemAdmin}
            <option value="">{$_('common.allTenants')}</option>
          {/if}
          {#each tenants as tenant}
            <option value={tenant.id}>{tenant.name}</option>
          {/each}
        </select>
        {#if isSystemAdmin && tenantFilter}
          <button
            on:click={handleClearFilter}
            class="px-3 py-2.5 text-gray-500 hover:text-gray-700 text-sm font-medium transition-colors"
          >
            {$_('common.clearFilter')}
          </button>
        {/if}
        {/if}
        {/if}
        {#if hasPermission(ACT.create)}
        <button
          on:click={openCreateModal}
          class="btn-primary px-5 py-2.5 rounded-xl font-semibold text-sm flex items-center gap-2"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4"/></svg>
          {$_('organizations.newOrganization')}
        </button>
        {/if}
      </div>
    </div>
  </div>

  <div class="mb-5">
    <input
      type="text"
      bind:value={searchQuery}
      on:input={handleSearch}
      placeholder="搜索组织名称"
      class="w-full max-w-sm px-4 py-2.5 bg-white border border-gray-200 rounded-xl text-sm text-gray-700 focus:outline-none focus:ring-2 focus:ring-brand-500/30"
    />
  </div>

  {#if loading}
    <LoadingSpinner />
  {:else if error}
    <div class="bg-rose-50 border border-rose-100 text-rose-600 px-5 py-4 rounded-2xl text-sm font-medium">{error}</div>
  {:else if organizations.length === 0}
    <div class="bg-white rounded-xl border border-gray-200 shadow-card">
      <EmptyState message={$_('organizations.noOrganizations')}>
        {#if hasPermission(ACT.create)}
        <button
          on:click={openCreateModal}
          class="mt-4 btn-primary px-5 py-2.5 rounded-lg font-semibold text-sm"
        >
          {$_('organizations.createFirst')}
        </button>
        {/if}
      </EmptyState>
    </div>
  {:else}
    <div class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4">
      {#each organizations as org (org.id)}
        <Link
          to="/organizations/{org.id}"
          class="group bg-white rounded-xl border border-gray-200 p-5 card card-interactive block"
        >
          <div class="flex items-start gap-4">
            <div class="w-10 h-10 rounded-lg bg-blue-600 flex items-center justify-center font-bold text-white text-sm flex-shrink-0 group-hover:scale-105 transition-transform duration-300">
              {org.name[0]?.toUpperCase() || '?'}
            </div>
            <div class="flex-1 min-w-0">
              <h3 class="text-gray-900 font-semibold text-[15px] truncate mb-0.5 group-hover:text-blue-600 transition-colors">
                {org.name}
              </h3>
              <div class="flex items-center gap-2 mt-1">
                {#if org.my_role}
                  <span class="inline-flex items-center px-1.5 py-0.5 text-[10px] font-semibold rounded {orgRoleColor(org.my_role)}">{org.my_role}</span>
                {/if}
              </div>
            </div>
          </div>
          <div class="mt-4 pt-4 border-t border-gray-100 flex items-center justify-between">
            <div>
              <p class="text-gray-400 text-xs">Created {new Date(org.created_at).toLocaleDateString()}</p>
              <p class="text-gray-400 text-xs mt-0.5">{getTenantName(org)}</p>
            </div>
            <svg class="w-4 h-4 text-gray-300 group-hover:text-blue-600 group-hover:translate-x-0.5 transition-all" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7"/>
            </svg>
          </div>
        </Link>
      {/each}
    </div>

    {#if organizations.length > 0}
      <div class="flex items-center justify-between mt-6 pt-4 border-t border-gray-100">
        <span class="text-xs text-gray-500">
          共 {orgTotal} 个组织{tenantFilter ? '（已筛选）' : ''}
        </span>
        <div class="flex items-center gap-1.5">
          <button
            on:click={orgPrev}
            disabled={orgOffset === 0 || loading}
            class="inline-flex items-center gap-1 px-3 py-1.5 text-xs font-semibold rounded-lg border border-gray-200 text-gray-600 bg-white transition-colors hover:bg-gray-50 hover:text-gray-900 hover:border-gray-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-white"
          >
            <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
            </svg>
            上一页
          </button>
          <span class="min-w-[84px] text-center text-xs font-medium text-gray-500 tabular-nums">
            {orgPage} / {orgTotalPages} 页
          </span>
          <button
            on:click={orgNext}
            disabled={orgPage >= orgTotalPages || loading}
            class="inline-flex items-center gap-1 px-3 py-1.5 text-xs font-semibold rounded-lg border border-gray-200 text-gray-600 bg-white transition-colors hover:bg-gray-50 hover:text-gray-900 hover:border-gray-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-white"
          >
            下一页
            <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
            </svg>
          </button>
        </div>
      </div>
    {/if}
  {/if}
</div>

{#if showCreateModal}
<div class="fixed inset-0 bg-black/40 flex items-center justify-center z-50 modal-overlay">
  <div class="bg-white rounded-xl p-6 w-full max-w-md shadow-elevated-lg border border-gray-200 modal-content">
    <h2 class="text-lg font-bold text-gray-900 mb-5">{$_('organizations.createOrganization')}</h2>
    <div class="space-y-4">
      <div>
        <label for="org-name" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('common.name')}</label>
        <input
          id="org-name"
          type="text"
          bind:value={newOrgName}
          placeholder={$_('organizations.organizationName')}
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
        />
      </div>
      {#if canManageTenants}
      <div>
        <label for="org-tenant" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('organizations.tenant')}</label>
        <select
          id="org-tenant"
          bind:value={newOrgTenantId}
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
        >
          {#if isSystemAdmin}
            <option value="">{$_('common.noTenant')} ({$_('organizations.global') || 'global'})</option>
          {/if}
          {#each tenants as tenant}
            <option value={tenant.id}>{tenant.name}</option>
          {/each}
        </select>
      </div>
      {/if}
      <div class="flex gap-3 justify-end pt-1">
        <button
          on:click={() => { showCreateModal = false; newOrgName = ''; }}
          class="px-4 py-2.5 text-gray-500 hover:text-gray-800 font-semibold text-sm transition-all rounded-lg hover:bg-gray-50"
        >
          {$_('common.cancel')}
        </button>
        <button
          on:click={handleCreate}
          disabled={creating || !newOrgName.trim() || (!isSystemAdmin && !newOrgTenantId)}
          class="btn-primary px-5 py-2.5 rounded-xl font-semibold text-sm disabled:opacity-50 disabled:cursor-not-allowed"
        >
          {creating ? $_('common.loading') : $_('common.create')}
        </button>
      </div>
    </div>
  </div>
</div>
{/if}