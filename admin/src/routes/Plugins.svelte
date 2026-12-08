<script>
  import { onMount } from 'svelte';
  import { Link } from 'svelte-routing';
  import { _ } from 'svelte-i18n';
  import { api } from '../lib/api.js';
  import { addToast } from '../stores/app.js';
  import { auth } from '../stores/auth.js';
  import { permissionStore } from '../stores/permission.js';
  import LoadingSpinner from '../components/LoadingSpinner.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import Pagination from '../components/Pagination.svelte';

  let plugins = [];
  const PAGE_SIZE = 20;
  let pageOffset = 0;
  let pluginSearch = '';

  $: filteredPlugins = plugins.filter(p => {
    const q = pluginSearch.trim().toLowerCase();
    if (!q) return true;
    return [p.name, p.description, p.manifest?.description]
      .some(v => (v || '').toLowerCase().includes(q));
  });
  $: pagedPlugins = filteredPlugins.slice(pageOffset, pageOffset + PAGE_SIZE);

  let loading = true;
  let error = '';
  let selected = null;
  let fileInput;
  let importing = false;
  let busyId = null;
  let probeResult = null;

  $: systemRoles = $permissionStore.systemRoles || [];
  $: isSuper = systemRoles.includes('super_admin');
  $: isMarketplaceAdmin = systemRoles.includes('marketplace_admin');
  $: canReview = isSuper || isMarketplaceAdmin;
  $: canImport = isSuper || ($permissionStore.tenantRoles || []).some(t => t.role === 'tenant_admin');
  $: skillBase = typeof window !== 'undefined' && window.location.pathname.startsWith('/user/') ? '/user/skills' : '/skills';

  onMount(loadPlugins);

  async function loadPlugins() {
    pageOffset = 0;
    loading = true;
    error = '';
    try {
      const res = await api.listPlugins({ limit: 100 });
      plugins = res.data || [];
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  function statusClass(status) {
    return {
      listed: 'bg-emerald-50 text-emerald-700 ring-emerald-600/20',
      pending_review: 'bg-amber-50 text-amber-700 ring-amber-600/20',
      rejected: 'bg-rose-50 text-rose-700 ring-rose-600/20',
      delisted: 'bg-gray-100 text-gray-600 ring-gray-500/20',
      draft: 'bg-gray-100 text-gray-600 ring-gray-500/20',
    }[status] || 'bg-gray-100 text-gray-600 ring-gray-500/20';
  }

  function statusLabel(status) {
    return $_('plugins.status.' + status);
  }

  function canManage(plugin) {
    return canReview || plugin.owner_id === $auth.identityId;
  }

  async function handleSubmit(plugin) {
    busyId = plugin.id;
    try {
      await api.submitPlugin(plugin.id);
      addToast($_('plugins.submitted'), 'success');
      await loadPlugins();
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      busyId = null;
    }
  }

  async function handleReview(plugin, approve) {
    let reason = null;
    if (!approve) {
      reason = prompt($_('plugins.rejectReason'));
      if (reason === null) return;
    }
    busyId = plugin.id;
    try {
      await api.reviewPlugin(plugin.id, approve, reason);
      addToast(approve ? $_('plugins.approved') : $_('plugins.rejected'), 'success');
      await loadPlugins();
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      busyId = null;
    }
  }

  async function handleDelist(plugin) {
    if (!confirm($_('plugins.delistConfirm', { values: { name: plugin.name } }))) return;
    busyId = plugin.id;
    try {
      await api.delistPlugin(plugin.id);
      addToast($_('plugins.delisted'), 'success');
      await loadPlugins();
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      busyId = null;
    }
  }

  async function handleInstall(plugin) {
    busyId = plugin.id;
    try {
      const blob = await api.installPlugin(plugin.id);
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = `${plugin.name}-${plugin.version || 'plugin'}.zip`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(url);
      addToast($_('plugins.installStarted'), 'success');
      await loadPlugins();
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      busyId = null;
    }
  }

  async function handleProbe(plugin) {
    busyId = plugin.id;
    try {
      const result = await api.probePluginMcp(plugin.id);
      probeResult = { plugin: plugin.name, ...result };
      addToast($_('plugins.probeSuccess', { values: { count: result.tools?.length || 0 } }), 'success');
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      busyId = null;
    }
  }

  async function handleFile(event) {
    const file = event.currentTarget.files?.[0];
    if (!file) return;
    importing = true;
    try {
      const formData = new FormData();
      formData.append('file', file);
      formData.append('owner_type', 'user');
      const res = await api.importAgentPlugin(formData);
      addToast($_('plugins.imported', { values: { count: res.skills?.length || 0 } }), 'success');
      await loadPlugins();
    } catch (e) {
      addToast(e.message, 'error');
    } finally {
      importing = false;
      event.currentTarget.value = '';
    }
  }
</script>

<div class="p-8">
  <div class="page-header flex items-center justify-between">
    <div>
      <h1 class="text-[28px] font-extrabold text-gray-800 tracking-tight">{$_('plugins.title')}</h1>
      <p class="text-gray-500 text-sm mt-1.5 font-medium">{$_('plugins.subtitle')}</p>
    </div>
    {#if canImport}
      <div class="flex items-center gap-2">
        <input bind:this={fileInput} type="file" accept=".zip" class="hidden" on:change={handleFile} />
        <button
          on:click={() => fileInput?.click()}
          disabled={importing}
          class="px-4 py-2.5 rounded-xl text-sm font-semibold text-blue-700 bg-blue-50 border border-blue-200 hover:bg-blue-100 disabled:opacity-50"
        >
          {importing ? $_('plugins.importing') : $_('plugins.import')}
        </button>
      </div>
    {/if}
  </div>

  {#if loading}
    <LoadingSpinner />
  {:else if error}
    <div class="bg-rose-50 border border-rose-100 text-rose-600 px-5 py-4 rounded-2xl text-sm font-medium">{error}</div>
  {:else if plugins.length === 0}
    <div class="bg-white rounded-2xl border border-gray-200 shadow-card">
      <EmptyState message={$_('plugins.empty')} />
    </div>
  {:else}
    <div class="mb-4">
      <input
        type="text"
        bind:value={pluginSearch}
        on:input={() => (pageOffset = 0)}
        placeholder={$_('common.searchPlaceholder')}
        class="w-full max-w-xs px-4 py-2.5 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
      />
    </div>
    <div class="bg-white rounded-2xl border border-gray-200 shadow-card overflow-hidden">
      <table class="w-full">
        <thead class="bg-gray-50 border-b border-gray-200">
          <tr>
            <th class="px-5 py-3 text-left text-xs font-semibold text-gray-500 uppercase tracking-wider">{$_('plugins.name')}</th>
            <th class="px-5 py-3 text-left text-xs font-semibold text-gray-500 uppercase tracking-wider">{$_('plugins.version')}</th>
            <th class="px-5 py-3 text-left text-xs font-semibold text-gray-500 uppercase tracking-wider">{$_('plugins.statusLabel')}</th>
            <th class="px-5 py-3 text-left text-xs font-semibold text-gray-500 uppercase tracking-wider">{$_('plugins.skills')}</th>
            <th class="px-5 py-3 text-left text-xs font-semibold text-gray-500 uppercase tracking-wider">MCP</th>
            <th class="px-5 py-3 text-left text-xs font-semibold text-gray-500 uppercase tracking-wider">{$_('plugins.installs')}</th>
            <th class="px-5 py-3 text-right text-xs font-semibold text-gray-500 uppercase tracking-wider">{$_('common.actions')}</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-gray-100">
          {#each pagedPlugins as plugin (plugin.id)}
            <tr class="hover:bg-gray-50">
              <td class="px-5 py-4">
                <button class="text-left" on:click={() => selected = plugin}>
                  <p class="text-sm font-semibold text-gray-900">{plugin.name}</p>
                  <p class="text-xs text-gray-400 max-w-[260px] truncate">{plugin.description || plugin.manifest?.description || ''}</p>
                </button>
              </td>
              <td class="px-5 py-4 text-sm text-gray-500 font-mono">{plugin.version || '-'}</td>
              <td class="px-5 py-4">
                <span class="inline-flex px-2.5 py-1 rounded-full text-[11px] font-semibold ring-1 {statusClass(plugin.status)}">
                  {statusLabel(plugin.status)}
                </span>
              </td>
              <td class="px-5 py-4 text-sm text-gray-600">{plugin.skills?.length || 0}</td>
              <td class="px-5 py-4 text-sm text-gray-600">{plugin.mcp_servers?.length || 0}</td>
              <td class="px-5 py-4 text-sm text-gray-600">{plugin.install_count || 0}</td>
              <td class="px-5 py-4">
                <div class="flex items-center justify-end gap-1.5">
                  {#if plugin.status === 'listed'}
                    <button on:click={() => handleInstall(plugin)} disabled={busyId === plugin.id}
                      class="px-2.5 py-1 text-[11px] font-semibold bg-blue-50 text-blue-700 border border-blue-200 rounded-lg hover:bg-blue-100 disabled:opacity-50">
                      {$_('plugins.install')}
                    </button>
                  {/if}
                  {#if canReview && plugin.mcp_servers?.length && plugin.runtime_location === 'server'}
                    <button on:click={() => handleProbe(plugin)} disabled={busyId === plugin.id}
                      class="px-2.5 py-1 text-[11px] font-semibold bg-purple-50 text-purple-700 border border-purple-200 rounded-lg hover:bg-purple-100 disabled:opacity-50">
                      {$_('plugins.testMcp')}
                    </button>
                  {/if}
                  {#if canReview && plugin.status === 'pending_review'}
                    <button on:click={() => handleReview(plugin, true)} disabled={busyId === plugin.id}
                      class="px-2.5 py-1 text-[11px] font-semibold bg-emerald-50 text-emerald-700 border border-emerald-200 rounded-lg hover:bg-emerald-100 disabled:opacity-50">
                      {$_('plugins.approve')}
                    </button>
                    <button on:click={() => handleReview(plugin, false)} disabled={busyId === plugin.id}
                      class="px-2.5 py-1 text-[11px] font-semibold bg-rose-50 text-rose-700 border border-rose-200 rounded-lg hover:bg-rose-100 disabled:opacity-50">
                      {$_('plugins.reject')}
                    </button>
                  {/if}
                  {#if canManage(plugin) && ['draft', 'rejected', 'delisted'].includes(plugin.status)}
                    <button on:click={() => handleSubmit(plugin)} disabled={busyId === plugin.id}
                      class="px-2.5 py-1 text-[11px] font-semibold bg-amber-50 text-amber-700 border border-amber-200 rounded-lg hover:bg-amber-100 disabled:opacity-50">
                      {$_('plugins.submit')}
                    </button>
                  {/if}
                  {#if canManage(plugin) && plugin.status === 'listed'}
                    <button on:click={() => handleDelist(plugin)} disabled={busyId === plugin.id}
                      class="px-2.5 py-1 text-[11px] font-semibold bg-gray-100 text-gray-600 border border-gray-200 rounded-lg hover:bg-gray-200 disabled:opacity-50">
                      {$_('plugins.delist')}
                    </button>
                  {/if}
                  <button on:click={() => selected = plugin}
                    class="px-2.5 py-1 text-[11px] font-semibold bg-gray-50 text-gray-600 border border-gray-200 rounded-lg hover:bg-gray-100">
                    {$_('common.view')}
                  </button>
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <Pagination
      total={filteredPlugins.length}
      limit={PAGE_SIZE}
      offset={pageOffset}
      loading={loading}
      unit="个"
      onChange={(next) => (pageOffset = next)}
    />
  {/if}

  {#if probeResult}
    <div class="fixed inset-0 bg-black/40 flex items-center justify-center z-[60] p-4" on:click={() => probeResult = null} role="dialog" aria-modal="true">
      <div class="bg-white rounded-2xl w-full max-w-xl max-h-[80vh] overflow-y-auto shadow-2xl" on:click|stopPropagation role="document">
        <div class="px-6 py-4 border-b border-gray-200 flex items-center justify-between">
          <h2 class="text-lg font-bold text-gray-900">MCP · {probeResult.plugin}</h2>
          <button on:click={() => probeResult = null} class="text-gray-400 hover:text-gray-600" aria-label={$_('common.close')}>
            <svg class="w-5 h-5" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12"/></svg>
          </button>
        </div>
        <div class="p-6 space-y-3">
          <p class="text-xs text-gray-500">{$_('plugins.sandbox')}: {probeResult.sandbox} · {$_(`plugins.tools`)}: {probeResult.tools?.length || 0}</p>
          <p class="text-xs text-gray-400 break-all">{$_('plugins.pluginData')}: {probeResult.plugin_data}</p>
          {#if probeResult.tools?.length}
            <div class="space-y-2">
              {#each probeResult.tools as tool}
                <div class="bg-gray-50 rounded-lg p-3">
                  <p class="text-sm font-semibold text-gray-800">{tool.name}</p>
                  <p class="text-xs text-gray-500 mt-0.5">{tool.description || ''}</p>
                </div>
              {/each}
            </div>
          {:else}
            <p class="text-sm text-gray-400">{$_('plugins.noTools')}</p>
          {/if}
        </div>
      </div>
    </div>
  {/if}

  {#if selected}
    <div class="fixed inset-0 bg-black/40 flex items-center justify-center z-50 p-4" on:click={() => selected = null} role="dialog" aria-modal="true">
      <div class="bg-white rounded-2xl w-full max-w-2xl max-h-[85vh] overflow-y-auto shadow-2xl" on:click|stopPropagation role="document">
        <div class="px-6 py-4 border-b border-gray-200 flex items-start justify-between">
          <div>
            <h2 class="text-lg font-bold text-gray-900">{selected.name}</h2>
            <p class="text-xs text-gray-400 mt-1">{selected.version || '-'} · {statusLabel(selected.status)}</p>
          </div>
          <button on:click={() => selected = null} class="text-gray-400 hover:text-gray-600" aria-label={$_('common.close')}>
            <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>
          </button>
        </div>
        <div class="p-6 space-y-4">
          <p class="text-sm text-gray-600">{selected.description || selected.manifest?.description || '-'}</p>
          <div class="grid grid-cols-2 gap-3 text-xs text-gray-500">
            <div class="bg-gray-50 rounded-lg p-3"><span class="font-semibold text-gray-700">Author:</span> {selected.manifest?.author?.name || '-'}</div>
            <div class="bg-gray-50 rounded-lg p-3"><span class="font-semibold text-gray-700">Visibility:</span> {selected.visibility}</div>
          </div>
          <div>
            <h3 class="text-sm font-semibold text-gray-800 mb-2">{$_('plugins.skills')}</h3>
            {#if selected.skills?.length}
              <div class="flex flex-wrap gap-2">
                {#each selected.skills as skill}
                  <Link to="{skillBase}/{skill.skill_id}" class="px-2.5 py-1 rounded-lg bg-blue-50 text-blue-700 text-xs font-medium">{skill.skill_id}</Link>
                {/each}
              </div>
            {:else}
              <p class="text-xs text-gray-400">{$_('plugins.noSkills')}</p>
            {/if}
          </div>
          <div>
            <h3 class="text-sm font-semibold text-gray-800 mb-2">MCP</h3>
            {#if selected.mcp_servers?.length}
              <div class="flex flex-wrap gap-2">
                {#each selected.mcp_servers as server}
                  <span class="px-2.5 py-1 rounded-lg bg-gray-100 text-gray-700 text-xs font-medium">{server.name} · {server.type}</span>
                {/each}
              </div>
            {:else}
              <p class="text-xs text-gray-400">{$_('plugins.noMcp')}</p>
            {/if}
          </div>
          {#if selected.runtime_location}
            <div class="bg-gray-50 rounded-lg p-3 text-xs text-gray-500">{$_('plugins.runtime')}: <span class="font-semibold text-gray-700">{selected.runtime_location}</span></div>
          {/if}
          {#if selected.review_comment}
            <div class="bg-rose-50 text-rose-700 rounded-lg p-3 text-xs">{$_('plugins.reviewReason')}: {selected.review_comment}</div>
          {/if}
          <div class="flex justify-end gap-2 pt-2">
            {#if selected.status === 'listed'}
              <button on:click={() => handleInstall(selected)} class="btn-primary px-4 py-2 rounded-lg text-sm font-semibold">{$_('plugins.install')}</button>
            {/if}
            <button on:click={() => selected = null} class="px-4 py-2 rounded-lg text-sm font-semibold text-gray-600 bg-gray-100 hover:bg-gray-200">{$_('common.close')}</button>
          </div>
        </div>
      </div>
    </div>
  {/if}
</div>
