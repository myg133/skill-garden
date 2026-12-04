<script>
  import { onMount } from 'svelte';
  import { _ } from 'svelte-i18n';
  import { navigate } from 'svelte-routing';
  import { api } from '../lib/api.js';
  import { permissionStore } from '../stores/permission.js';
  import { selectedTenant, availableTenants, selectTenant } from '../stores/tenant.js';

  let tenants = [];
  let loading = true;
  let lastLoadedFor = '';

  $: isSuper = ($permissionStore.systemRoles || []).includes('super_admin');
  $: tenantRoles = $permissionStore.tenantRoles || [];
  $: canSwitch = ($permissionStore.systemRoles || []).includes('super_admin') || tenantRoles.length > 0;

  onMount(() => {
    if ($permissionStore.loaded) refresh();
  });

  $: if ($permissionStore.loaded) {
    const key = `${isSuper}:${tenantRoles.map(t => t.tenant_id).join(',')}`;
    if (key !== lastLoadedFor) {
      lastLoadedFor = key;
      refresh();
    }
  }

  async function refresh() {
    if (!canSwitch) {
      tenants = [];
      availableTenants.set([]);
      loading = false;
      return;
    }
    loading = true;
    try {
      const res = await api.listTenants({ limit: 100 });
      tenants = res.data || [];
    } catch {
      tenants = tenantRoles.map(t => ({ id: t.tenant_id, name: t.tenant_name, slug: '' }));
    }
    availableTenants.set(tenants);

    const current = $selectedTenant;
    const stillAvailable = current && tenants.some(t => t.id === current.id);
    if (current && !stillAvailable) {
      selectTenant(null);
    } else if (!current && tenants.length === 1) {
      selectTenant(tenants[0]);
    }
    loading = false;
  }

  function tenantLabel(tenant) {
    const duplicates = tenants.filter(t => t.name === tenant.name).length > 1;
    return duplicates && tenant.slug ? `${tenant.name} · ${tenant.slug}` : tenant.name;
  }

  function handleChange(event) {
    const id = event.currentTarget.value;
    if (!id) {
      selectTenant(null);
      navigate('/tenants');
      return;
    }
    const tenant = tenants.find(t => t.id === id);
    if (!tenant) return;
    selectTenant(tenant);
    navigate(`/tenants/${tenant.id}`);
  }
</script>

{#if canSwitch && !loading && tenants.length > 0}
  <div class="px-3 pt-3 pb-1">
    <label for="tenant-switcher" class="block px-1 mb-1.5 text-[10px] font-bold uppercase tracking-wider text-gray-400">
      {$_('nav.currentTenant')}
    </label>
    <div class="relative">
      <select
        id="tenant-switcher"
        value={$selectedTenant?.id || ''}
        on:change={handleChange}
        class="w-full appearance-none bg-gray-50 border border-gray-200 rounded-lg pl-8 pr-8 py-2 text-xs font-semibold text-gray-700 hover:border-gray-300 focus:outline-none focus:ring-2 focus:ring-blue-500/20 focus:border-blue-500"
      >
        {#if isSuper}
          <option value="">{$_('nav.allTenants')}</option>
        {/if}
        {#each tenants as tenant (tenant.id)}
          <option value={tenant.id}>{tenantLabel(tenant)}</option>
        {/each}
      </select>
      <svg class="absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-gray-400 pointer-events-none" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8" d="M19 21V5a2 2 0 00-2-2H7a2 2 0 00-2 2v16m14 0h2m-2 0h-5m-9 0H3m2 0h5M9 7h1m-1 4h1m4-4h1m-1 4h1m-5 10v-5a1 1 0 011-1h2a1 1 0 011 1v5m-4 0h4"/>
      </svg>
      <svg class="absolute right-2.5 top-1/2 -translate-y-1/2 w-3 h-3 text-gray-400 pointer-events-none" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7"/>
      </svg>
    </div>
  </div>
{/if}
