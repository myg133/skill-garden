<script>
  import { onMount } from 'svelte';
  import { get } from 'svelte/store';
  import { Link } from 'svelte-routing';
  import { _ } from 'svelte-i18n';
  import { api } from '../lib/api.js';
  import { addToast } from '../stores/app.js';
  import { hasPermission } from '../stores/permission.js';
  import { selectedOrg } from '../stores/org.js';
  import { selectedTenant, onTenantChange } from '../stores/tenant.js';
  import { ACTIONS } from '../config/actions.js';
  import LoadingSpinner from '../components/LoadingSpinner.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import Pagination from '../components/Pagination.svelte';

  const ACT = ACTIONS.Groups;
  let groups = [];
  const PAGE_SIZE = 20;
  let pageOffset = 0;
  let groupSearch = '';

  $: filteredGroups = groups.filter(g => {
    const q = groupSearch.trim().toLowerCase();
    if (!q) return true;
    return [g.name, g.slug, g.description, g.group_type, getOrgName(g.organization_id)]
      .some(v => (v || '').toLowerCase().includes(q));
  });
  $: pagedGroups = filteredGroups.slice(pageOffset, pageOffset + PAGE_SIZE);

  let organizations = [];
  let loading = true;
  let error = '';
  let showCreateModal = false;
  let selectedOrgId = '';
  let lastLoadedOrgId = null;
  let unsubscribeOrg = () => {};
  let unsubscribeTenant = () => {};
  let newGroup = { organization_id: '', name: '', slug: '', description: '', group_type: 'team', visibility: 'private' };
  let creating = false;

  let showPermissionConfig = false;
  let defaultPermissions = null;
  let permissionToggles = {};

  const permissionLabels = {
    'group:read': 'Read Group',
    'group:update': 'Update Group',
    'group:delete': 'Delete Group',
    'group:member_read': 'Read Members',
    'group:member_add': 'Add Members',
    'group:member_remove': 'Remove Members',
    'group:member_role_assign': 'Assign Roles',
    'skill:read': 'Read Skills',
    'skill:read_content': 'Read Skill Content',
    'skill:update': 'Update Skills',
    'skill:delete': 'Delete Skills',
    'skill:install': 'Install Skills',
    'skill:version_create': 'Create Versions',
    'skill:version_rollback': 'Rollback Versions',
    'skill:submit_review': 'Submit Review',
    'skill:approve_review': 'Approve Review',
    'skill:reject_review': 'Reject Review',
    'skill:change_visibility': 'Change Visibility',
    'skill:associate_group': 'Associate Group',
    'skill:dissociate_group': 'Dissociate Group',
  };

  const groupTypes = ['team', 'project', 'department'];

  onMount(() => {
    void init();
    return () => {
      unsubscribeOrg();
      unsubscribeTenant();
    };
  });

  async function init() {
    await loadOrganizations();
    await Promise.all([loadGroups(), loadDefaultPermissions()]);
    unsubscribeOrg = selectedOrg.subscribe(org => {
      const id = resolveOrgId(org);
      if (id && id !== lastLoadedOrgId) {
        selectedOrgId = id;
        loadGroups();
      }
    });
    unsubscribeTenant = onTenantChange(async () => {
      await loadOrganizations();
      await loadGroups();
    });
  }

  function resolveOrgId(org) {
    const match = org && organizations.find(o => o.id === org.id);
    return match ? match.id : (organizations[0]?.id || '');
  }

  async function loadGroups() {
    pageOffset = 0;
    const orgId = selectedOrgId;
    lastLoadedOrgId = orgId;
    error = '';
    if (!orgId) {
      groups = [];
      loading = false;
      return;
    }
    loading = true;
    try {
      // 团队已与组织解耦：按租户列出（后端按调用者租户自动收敛）
      const res = await api.listGroups({ limit: 100 });
      if (orgId !== selectedOrgId) return;
      groups = res.data || [];
    } catch (e) {
      if (orgId === selectedOrgId) error = e.message;
    } finally {
      if (orgId === selectedOrgId) loading = false;
    }
  }

  async function loadOrganizations() {
    try {
      const params = { limit: 100 };
      if ($selectedTenant?.id) params.tenant_id = $selectedTenant.id;
      const res = await api.listOrganizations(params);
      organizations = res.data || [];
      selectedOrgId = resolveOrgId(get(selectedOrg));
    } catch (e) {
      addToast('组织列表加载失败', 'warning');
    }
  }

  async function loadDefaultPermissions() {
    try {
      defaultPermissions = await api.listGroupDefaultPermissions();
      resetPermissionToggles();
    } catch (e) {
      addToast('权限列表加载失败', 'warning');
    }
  }

  function resetPermissionToggles() {
    permissionToggles = {};
    if (defaultPermissions) {
      for (const [role, perms] of Object.entries(defaultPermissions)) {
        for (const permCode of perms) {
          permissionToggles[`${role}:${permCode}`] = true;
        }
      }
    }
  }

  function getPermLabel(code) {
    return permissionLabels[code] || code;
  }

  function openCreateModal() {
    if (selectedOrgId) newGroup.organization_id = selectedOrgId;
    showCreateModal = true;
    showPermissionConfig = false;
    resetPermissionToggles();
  }

  async function handleCreate() {
    if (!newGroup.name.trim() || !newGroup.slug.trim()) return;
    creating = true;
    try {
      const data = { ...newGroup };
      // 团队归属租户跟随顶栏当前租户
      if ($selectedTenant?.id) data.tenant_id = $selectedTenant.id;
      if (!data.organization_id) delete data.organization_id;
      if (showPermissionConfig && permissionToggles && defaultPermissions) {
        const overrides = [];
        for (const [role, perms] of Object.entries(defaultPermissions)) {
          for (const permCode of perms) {
            if (!permissionToggles[`${role}:${permCode}`]) {
              overrides.push({ role_name: role, permission_code: permCode, granted: false });
            }
          }
        }
        if (overrides.length > 0) {
          data.permission_overrides = overrides;
        }
      }
      await api.createGroup(data);
      newGroup = { organization_id: '', name: '', slug: '', description: '', group_type: 'team' };
      showCreateModal = false;
      showPermissionConfig = false;
      addToast('Group created', 'success');
      await loadGroups();
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      creating = false;
    }
  }

  async function handleDelete(id) {
    if (!confirm('Delete this group?')) return;
    try {
      await api.deleteGroup(id);
      addToast('Group deleted', 'success');
      await loadGroups();
    } catch (e) {
      addToast(e.message, 'error');
    }
  }

  function getTypeColor(type) {
    switch (type) {
      case 'team': return 'bg-blue-100 text-blue-700';
      case 'project': return 'bg-purple-100 text-purple-700';
      case 'department': return 'bg-emerald-100 text-emerald-700';
      default: return 'bg-gray-100 text-gray-700';
    }
  }

  function getOrgName(orgId) {
    // 团队与组织解耦后，归属部门是可选的标签
    if (!orgId) return '—';
    const org = organizations.find(o => o.id === orgId);
    return org ? org.name : orgId;
  }
</script>

<div class="p-8">
  <div class="page-header">
    <div class="flex items-center justify-between">
      <div>
        <h1 class="text-[28px] font-extrabold text-gray-800 tracking-tight">{$_('groups.title')}</h1>
        <p class="text-gray-500 text-sm mt-1.5 font-medium">{$_('groups.description')}</p>
      </div>
      {#if hasPermission(ACT.create)}
      <button
        on:click={openCreateModal}
        class="btn-primary px-5 py-2.5 rounded-xl font-semibold text-sm flex items-center gap-2"
      >
        <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4"/></svg>
        {$_('groups.newGroup')}
      </button>
      {/if}
    </div>
  </div>

  {#if loading}
    <LoadingSpinner />
  {:else if error}
    <div class="bg-red-50 border border-red-100 text-red-600 px-5 py-4 rounded-xl text-sm font-medium">{error}</div>
  {:else if groups.length === 0}
    <div class="bg-white rounded-xl border border-gray-200 shadow-card">
      <EmptyState message={$_('groups.noGroups')}>
        {#if hasPermission(ACT.create)}
        <button
          on:click={openCreateModal}
          class="mt-4 btn-primary px-5 py-2.5 rounded-lg font-semibold text-sm"
        >
          {$_('groups.createFirst')}
        </button>
        {/if}
      </EmptyState>
    </div>
  {:else}
    <div class="mb-4">
      <input
        type="text"
        bind:value={groupSearch}
        on:input={() => (pageOffset = 0)}
        placeholder={$_('common.searchPlaceholder')}
        class="w-full max-w-xs px-4 py-2.5 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
      />
    </div>
    <div class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4">
      {#each pagedGroups as group (group.id)}
        <div class="relative">
          <Link
            to="/groups/{group.id}"
            class="block bg-white rounded-xl border border-gray-200 p-5 card card-interactive"
          >
            <div class="flex items-start gap-4">
              <div class="w-10 h-10 rounded-lg bg-blue-600 flex items-center justify-center font-bold text-white text-sm flex-shrink-0">
                {group.name[0]?.toUpperCase() || '?'}
              </div>
              <div class="flex-1 min-w-0">
                <h3 class="text-gray-900 font-semibold text-[15px] truncate mb-0.5">{group.name}</h3>
                <p class="text-gray-400 text-xs font-mono truncate">{group.slug}</p>
              </div>
              <span class="px-2 py-1 rounded text-xs font-medium {getTypeColor(group.group_type)}">
                {group.group_type}
              </span>
            </div>
            <div class="mt-4 pt-4 border-t border-gray-100">
              <p class="text-gray-400 text-xs mb-2">{$_('groups.organization')}: {getOrgName(group.organization_id)}</p>
              {#if group.description}
                <p class="text-gray-600 text-sm">{group.description}</p>
              {/if}
            </div>
          </Link>
          {#if hasPermission(ACT.delete)}
          <button
            on:click={() => handleDelete(group.id)}
            class="absolute top-3 right-3 p-2 rounded-lg text-gray-400 hover:text-red-500 hover:bg-red-50 transition-all z-10"
            title="Delete"
          >
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16"/></svg>
          </button>
          {/if}
        </div>
      {/each}
    </div>
    <Pagination
      total={filteredGroups.length}
      limit={PAGE_SIZE}
      offset={pageOffset}
      loading={loading}
      unit="个"
      onChange={(next) => (pageOffset = next)}
    />
  {/if}
</div>

{#if showCreateModal}
<div class="fixed inset-0 bg-black/40 flex items-center justify-center z-50 modal-overlay">
  <div class="bg-white rounded-xl p-6 w-full max-w-lg shadow-elevated-lg border border-gray-200 modal-content max-h-[90vh] overflow-y-auto">
    <h2 class="text-lg font-bold text-gray-800 mb-5">{$_('groups.createGroup')}</h2>
    <div class="space-y-4">
      <div>
        <label for="group-org" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('groups.organization')}</label>
        <select
          id="group-org"
          bind:value={newGroup.organization_id}
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
        >
          <option value="" disabled selected hidden>{$_('groups.selectOrganization')}</option>
          {#each organizations as org}
            <option value={org.id}>{org.name}</option>
          {/each}
        </select>
      </div>
      <div>
        <label for="group-name" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('groups.name')}</label>
        <input
          id="group-name"
          type="text"
          bind:value={newGroup.name}
          placeholder="Group name"
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
        />
      </div>
      <div>
        <label for="group-slug" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('groups.slug')}</label>
        <input
          id="group-slug"
          type="text"
          bind:value={newGroup.slug}
          placeholder="group-slug"
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
        />
      </div>
      <div>
        <label for="group-type" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('common.type')}</label>
        <select
          id="group-type"
          bind:value={newGroup.group_type}
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
        >
          {#each groupTypes as type}
            <option value={type}>{type}</option>
          {/each}
        </select>
      </div>
      <div>
        <label for="group-visibility" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">
          {$_('groups.visibility') || '可见性'}
        </label>
        <select
          id="group-visibility"
          bind:value={newGroup.visibility}
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
        >
          <option value="private">{$_('groups.visibilityPrivate') || '私有 — 仅团队成员可见'}</option>
          <option value="tenant">{$_('groups.visibilityTenant') || '租户可见 — 同租户可查看'}</option>
        </select>
        <p class="mt-1 text-xs text-gray-400">
          {$_('groups.visibilityHint') || '私有团队只有成员看得到；租户可见的团队同租户其他成员也能找到。'}
        </p>
      </div>
      <div>
        <label for="group-desc" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('groups.descriptionOptional')}</label>
        <textarea
          id="group-desc"
          bind:value={newGroup.description}
          placeholder="Group description"
          rows="2"
          class="w-full px-4 py-3 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900 resize-none"
        ></textarea>
      </div>

      <div class="border-t border-gray-200 pt-4">
        <button
          on:click={() => showPermissionConfig = !showPermissionConfig}
          class="w-full flex items-center justify-between px-4 py-3 rounded-xl border border-gray-200 bg-white hover:bg-gray-50 transition-colors text-sm font-medium text-gray-700"
        >
          <span>{$_('groups.configureDefaultPermissions')}</span>
          <svg class="w-4 h-4 transition-transform {showPermissionConfig ? 'rotate-180' : ''}" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7"/></svg>
        </button>

        {#if showPermissionConfig && defaultPermissions}
          <div class="mt-4 bg-white rounded-xl border border-gray-200 overflow-hidden">
            <div class="grid grid-cols-2 divide-x divide-surface-200">
              <div>
                <div class="px-4 py-2.5 bg-amber-50 border-b border-gray-200">
                  <h3 class="font-semibold text-gray-700 text-xs uppercase tracking-wider">{$_('groups.lead')}</h3>
                </div>
                <div class="max-h-[300px] overflow-y-auto divide-y divide-gray-100">
                  {#each defaultPermissions.lead as permCode}
                    <div class="px-4 py-2.5 flex items-center justify-between hover:bg-gray-50 transition-colors">
                      <span class="text-xs text-gray-700 font-medium">{getPermLabel(permCode)}</span>
                      <button
                        on:click={() => permissionToggles[`lead:${permCode}`] = !permissionToggles[`lead:${permCode}`]}
                        class="relative inline-flex h-5 w-9 items-center rounded-full transition-colors {permissionToggles[`lead:${permCode}`] ? 'bg-emerald-500' : 'bg-gray-300'}"
                        title={permissionToggles[`lead:${permCode}`] ? 'Click to deny' : 'Click to grant'}
                      >
                        <span class="inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform {permissionToggles[`lead:${permCode}`] ? 'translate-x-[18px]' : 'translate-x-[3px]'} shadow-sm" />
                      </button>
                    </div>
                  {/each}
                </div>
              </div>
              <div>
                <div class="px-4 py-2.5 bg-gray-50 border-b border-gray-200">
                  <h3 class="font-semibold text-gray-700 text-xs uppercase tracking-wider">{$_('groups.member')}</h3>
                </div>
                <div class="max-h-[300px] overflow-y-auto divide-y divide-gray-100">
                  {#each defaultPermissions.member as permCode}
                    <div class="px-4 py-2.5 flex items-center justify-between hover:bg-gray-50 transition-colors">
                      <span class="text-xs text-gray-700 font-medium">{getPermLabel(permCode)}</span>
                      <button
                        on:click={() => permissionToggles[`member:${permCode}`] = !permissionToggles[`member:${permCode}`]}
                        class="relative inline-flex h-5 w-9 items-center rounded-full transition-colors {permissionToggles[`member:${permCode}`] ? 'bg-emerald-500' : 'bg-gray-300'}"
                        title={permissionToggles[`member:${permCode}`] ? 'Click to deny' : 'Click to grant'}
                      >
                        <span class="inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform {permissionToggles[`member:${permCode}`] ? 'translate-x-[18px]' : 'translate-x-[3px]'} shadow-sm" />
                      </button>
                    </div>
                  {/each}
                </div>
              </div>
            </div>
          </div>
        {/if}
      </div>

      <div class="flex gap-3 justify-end pt-1">
        <button
          on:click={() => { showCreateModal = false; showPermissionConfig = false; newGroup = { organization_id: '', name: '', slug: '', description: '', group_type: 'team' }; }}
          class="px-4 py-2.5 text-gray-500 hover:text-gray-800 font-semibold text-sm transition-all rounded-lg hover:bg-gray-50"
        >
          {$_('common.cancel')}
        </button>
        <button
          on:click={handleCreate}
          disabled={creating || !newGroup.organization_id || !newGroup.name.trim() || !newGroup.slug.trim()}
          class="btn-primary px-5 py-2.5 rounded-xl font-semibold text-sm disabled:opacity-50 disabled:cursor-not-allowed"
        >
          {creating ? $_('common.loading') : $_('common.create')}
        </button>
      </div>
    </div>
  </div>
</div>
{/if}
