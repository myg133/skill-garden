<script>
  import { onMount } from 'svelte';
  import { _ } from 'svelte-i18n';
  import { api } from '../lib/api.js';
  import AuditTable from '../components/AuditTable.svelte';
  import Pagination from '../components/Pagination.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import LoadingSpinner from '../components/LoadingSpinner.svelte';
  import { selectedTenant, onTenantChange } from '../stores/tenant.js';

  let logs = [];
  // 日期筛选在前端做，所以这里对已加载结果本地分页（总数即筛选后的条数）
  const PAGE_SIZE = 20;
  let pageOffset = 0;
  $: pagedLogs = logs.slice(pageOffset, pageOffset + PAGE_SIZE);
  let loading = true;
  let error = '';

  let filters = {
    action: '',
    agent_id: '',
    from_date: '',
    to_date: ''
  };

  async function fetchLogs() {
    pageOffset = 0;
    loading = true;
    try {
      const params = {};
      if ($selectedTenant?.id) params.tenant_id = $selectedTenant.id;
      if (filters.action) params.action = filters.action;
      if (filters.agent_id) params.agent_id = filters.agent_id;
      params.limit = 50;

      let res = await api.listAuditLogs(params);
      logs = res.data || [];

      if (filters.from_date || filters.to_date) {
        const from = filters.from_date ? new Date(filters.from_date).getTime() : 0;
        const to = filters.to_date ? new Date(filters.to_date + 'T23:59:59').getTime() : Infinity;
        logs = logs.filter(log => {
          const t = new Date(log.timestamp).getTime();
          return t >= from && t <= to;
        });
      }
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  function resetFilters() {
    filters = { action: '', agent_id: '', from_date: '', to_date: '' };
    fetchLogs();
  }

  onMount(() => {
    void fetchLogs();
    return onTenantChange(() => {
      void fetchLogs();
    });
  });
</script>

<div class="p-8">
  <div class="page-header">
    <h1 class="text-[28px] font-extrabold text-gray-800 tracking-tight">{$_('auditLogs.title')}</h1>
    <p class="text-gray-500 text-sm mt-1.5 font-medium">{$_('auditLogs.title')}</p>
  </div>

  <div class="bg-white rounded-xl border border-gray-200 p-6 mb-6 shadow-card">
    <div class="grid grid-cols-5 gap-4 items-end">
      <div>
        <label for="audit-action" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('auditLogs.action')}</label>
        <select id="audit-action" bind:value={filters.action} class="w-full px-4 py-2.5 border border-gray-200 rounded-lg text-sm font-medium text-gray-600 input-focus outline-none bg-white select-caret">
          <option value="">{$_('auditLogs.allActions')}</option>
          <option value="skill_create">skill_create</option>
          <option value="skill_approve">skill_approve</option>
          <option value="skill_reject">skill_reject</option>
          <option value="skill_update">skill_update</option>
          <option value="skill_delete">skill_delete</option>
        </select>
      </div>
      <div>
        <label for="audit-agent" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('auditLogs.actor')}</label>
        <input
          id="audit-agent"
          bind:value={filters.agent_id}
          placeholder={$_('auditLogs.filterByActor')}
          class="w-full px-4 py-2.5 border border-gray-200 rounded-lg text-sm input-focus outline-none placeholder:text-gray-300 bg-white"
        />
      </div>
      <div>
        <label for="audit-from" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('common.date')}</label>
        <input
          id="audit-from"
          type="date"
          bind:value={filters.from_date}
          class="w-full px-4 py-2.5 border border-gray-200 rounded-lg text-sm text-gray-600 input-focus outline-none bg-white"
        />
      </div>
      <div>
        <label for="audit-to" class="block text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2">{$_('common.date')}</label>
        <input
          id="audit-to"
          type="date"
          bind:value={filters.to_date}
          class="w-full px-4 py-2.5 border border-gray-200 rounded-lg text-sm text-gray-600 input-focus outline-none bg-white"
        />
      </div>
      <div class="flex gap-2">
        <button
          on:click={fetchLogs}
          class="btn-primary px-5 py-2.5 rounded-xl text-sm font-semibold"
        >
          {$_('common.search')}
        </button>
        <button
          on:click={resetFilters}
          class="btn-secondary px-4 py-2.5 rounded-xl text-sm font-medium"
        >
          {$_('common.reset')}
        </button>
      </div>
    </div>
  </div>

  {#if loading}
    <LoadingSpinner />
  {:else if error}
    <div class="bg-red-50 border border-red-100 text-red-600 px-5 py-4 rounded-xl text-sm font-medium">{error}</div>
  {:else if logs.length === 0}
    <div class="bg-white rounded-xl border border-gray-200 shadow-card">
      <EmptyState message={$_('auditLogs.noLogsMatch')} />
    </div>
  {:else}
    <div class="bg-white rounded-xl border border-gray-200 overflow-hidden shadow-card">
      <AuditTable logs={pagedLogs} />
  <Pagination
    total={logs.length}
    limit={PAGE_SIZE}
    offset={pageOffset}
    loading={loading}
    unit="条"
    onChange={(next) => (pageOffset = next)}
  />
    </div>
  {/if}
</div>