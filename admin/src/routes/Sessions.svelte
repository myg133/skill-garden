<script>
  import { onMount } from 'svelte';
  import { _ } from 'svelte-i18n';
  import { api } from '../lib/api.js';
  import { addToast } from '../stores/app.js';
  import { hasPermission } from '../stores/permission.js';
  import { ACTIONS } from '../config/actions.js';
  import LoadingSpinner from '../components/LoadingSpinner.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import Badge from '../components/Badge.svelte';
  import Pagination from '../components/Pagination.svelte';
  import { selectedTenant, onTenantChange } from '../stores/tenant.js';

  const ACT = ACTIONS.Sessions;

  let sessions = [];
  const PAGE_SIZE = 20;
  let pageOffset = 0;
  let hasMore = false;
  let loading = true;
  let error = '';
  let filter = 'all';

  onMount(() => {
    void loadSessions();
    return onTenantChange(() => {
      void loadSessions();
    });
  });

  async function loadSessions() {
    loading = true;
    error = '';
    try {
      const params = filter !== 'all' ? { status: filter } : {};
      if ($selectedTenant?.id) params.tenant_id = $selectedTenant.id;
      const res = await api.listSessions({ ...params, limit: PAGE_SIZE, offset: pageOffset });
      sessions = res.data || [];
      // 接口不返回总数，用「本页是否满页」推断
      hasMore = sessions.length === PAGE_SIZE;
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  async function handleEndSession(id) {
    if (!confirm('End this session?')) return;
    try {
      await api.endSession(id);
      addToast('Session ended', 'success');
      await loadSessions();
    } catch (e) {
      addToast(e.message, 'error');
    }
  }

  function handleFilterChange() {
    loadSessions();
  }

  function formatDuration(start, end) {
    if (!start) return 'N/A';
    const ms = new Date(end || Date.now()) - new Date(start);
    const mins = Math.floor(ms / 60000);
    if (mins < 60) return `${mins}m`;
    const hours = Math.floor(mins / 60);
    return `${hours}h ${mins % 60}m`;
  }
</script>

<div class="p-8">
  <div class="page-header">
    <div class="flex items-center justify-between">
      <div>
        <h1 class="text-[28px] font-extrabold text-gray-800 tracking-tight">{$_('sessions.title')}</h1>
        <p class="text-gray-500 text-sm mt-1.5 font-medium">{$_('sessions.description')}</p>
      </div>
      <div class="flex gap-2.5">
        <select
          bind:value={filter}
          on:change={handleFilterChange}
          aria-label="Filter by status"
          class="px-4 py-2.5 border border-gray-200 rounded-xl text-sm font-medium text-gray-600 input-focus outline-none bg-white select-caret"
        >
          <option value="all">All Sessions</option>
          <option value="active">Active</option>
          <option value="ended">Ended</option>
        </select>
        <button
          on:click={loadSessions}
          class="btn-secondary px-4 py-2.5 rounded-xl text-sm font-medium flex items-center gap-1.5"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15"/></svg>
          Refresh
        </button>
      </div>
    </div>
  </div>

  {#if loading}
    <LoadingSpinner />
  {:else if error}
    <div class="bg-rose-50 border border-rose-100 text-rose-600 px-5 py-4 rounded-2xl text-sm font-medium">{error}</div>
  {:else if sessions.length === 0}
    <div class="bg-white rounded-2xl border border-gray-200 shadow-card">
      <EmptyState message={$_('sessions.noSessionsFound')} />
    </div>
  {:else}
    <div class="bg-white rounded-2xl border border-gray-200 overflow-hidden shadow-card">
      <table class="w-full">
        <thead>
          <tr class="border-b border-gray-100 bg-gray-50">
            <th class="px-5 py-4 text-left text-xs font-semibold text-gray-400 uppercase tracking-wider">{$_('sessions.sessionId')}</th>
            <th class="px-5 py-4 text-left text-xs font-semibold text-gray-400 uppercase tracking-wider">{$_('nav.identities')}</th>
            <th class="px-5 py-4 text-left text-xs font-semibold text-gray-400 uppercase tracking-wider">{$_('sessions.organization')}</th>
            <th class="px-5 py-4 text-left text-xs font-semibold text-gray-400 uppercase tracking-wider">{$_('common.status')}</th>
            <th class="px-5 py-4 text-left text-xs font-semibold text-gray-400 uppercase tracking-wider">{$_('sessions.duration')}</th>
            <th class="px-5 py-4 text-left text-xs font-semibold text-gray-400 uppercase tracking-wider">{$_('common.created')}</th>
            <th class="px-5 py-4 text-right text-xs font-semibold text-gray-400 uppercase tracking-wider">{$_('common.actions')}</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-gray-50">
          {#each sessions as session (session.id)}
            <tr class="table-row">
              <td class="px-5 py-4 text-gray-700 text-xs font-mono font-medium">{session.id}</td>
              <td class="px-5 py-4 text-gray-500 text-sm">{session.identity_display_name || session.identity_name}</td>
              <td class="px-5 py-4 text-gray-500 text-sm">{session.tenant_name || session.org_name}</td>
              <td class="px-5 py-4">
                <Badge status={session.status} />
              </td>
              <td class="px-5 py-4 text-gray-500 text-sm font-medium stat-number">
                {formatDuration(session.created_at, session.ended_at)}
              </td>
              <td class="px-5 py-4 text-gray-400 text-sm">
                {new Date(session.created_at).toLocaleString()}
              </td>
              <td class="px-5 py-4 text-right">
                {#if session.status === 'active' && hasPermission(ACT.end)}
                  <button
                    on:click={() => handleEndSession(session.id)}
                    class="text-rose-500 hover:text-rose-600 text-sm font-semibold transition-colors"
                  >
                    {$_('sessions.endSession')}
                  </button>
                {:else if session.status !== 'active'}
                  <span class="text-gray-300 text-sm font-medium">{$_('sessions.endedLabel')}</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <Pagination
      total={null}
      hasMore={hasMore}
      limit={PAGE_SIZE}
      offset={pageOffset}
      loading={loading}
      unit="个"
      onChange={(next) => {
        pageOffset = next;
        loadSessions();
      }}
    />
  {/if}
</div>