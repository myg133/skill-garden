<script>
  import { onMount } from 'svelte';
  import { _ } from 'svelte-i18n';
  import { api } from '../lib/api.js';
  import { hasPermission } from '../stores/permission.js';
  import { selectedOrg, isPersonalSpace } from '../stores/org.js';
  import ReviewActions from '../components/ReviewActions.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import LoadingSpinner from '../components/LoadingSpinner.svelte';
  import Pagination from '../components/Pagination.svelte';

  let skills = [];
  let marketplaceSkills = [];
  let delistRequestSkills = [];
  let updateRequestSkills = [];
  const PAGE_SIZE = 20;
  let pageOffset = 0;
  let reviewSearch = '';
  let loading = true;
  let error = '';
  let activeQueue = 'internal';

  function skillMatches(s, raw) {
    const q = raw.trim().toLowerCase();
    if (!q) return true;
    return [s.name, s.description, s.author_name, s.author_agent_id, s.version]
      .some(v => (v || '').toLowerCase().includes(q));
  }

  $: filteredSkills = skills.filter(s => skillMatches(s, reviewSearch));
  $: pagedSkills = filteredSkills.slice(pageOffset, pageOffset + PAGE_SIZE);
  $: filteredMarketplaceSkills = marketplaceSkills.filter(s => skillMatches(s, reviewSearch));
  $: pagedMarketplaceSkills = filteredMarketplaceSkills.slice(pageOffset, pageOffset + PAGE_SIZE);
  $: filteredDelistSkills = delistRequestSkills.filter(s => skillMatches(s, reviewSearch));
  $: pagedDelistSkills = filteredDelistSkills.slice(pageOffset, pageOffset + PAGE_SIZE);
  $: filteredUpdateSkills = updateRequestSkills.filter(s => skillMatches(s, reviewSearch));
  $: pagedUpdateSkills = filteredUpdateSkills.slice(pageOffset, pageOffset + PAGE_SIZE);

  // 切换队列后回到第一页
  let lastQueue = activeQueue;
  $: if (activeQueue !== lastQueue) {
    lastQueue = activeQueue;
    pageOffset = 0;
  }

  $: canReviewInternal = hasPermission('skill:approve_review') || hasPermission('skill:reject_review');
  $: canReviewMarketplace = hasPermission('marketplace:review_approve') || hasPermission('marketplace:review_reject');
  $: currentOrgId = $selectedOrg?.id || null;

  async function loadData() {
    pageOffset = 0;
    loading = true;
    error = '';
    try {
      const params = { page_size: 200 };
      // 如果选中了组织，只加载该组织的 skill
      if (currentOrgId && !$isPersonalSpace) {
        params.org_id = currentOrgId;
      }
      const res = await api.listSkills(params);
      const allSkills = res.data || [];
      skills = allSkills.filter(s => s.status === 'pending_review');
      marketplaceSkills = allSkills.filter(s => s.marketplace_status === 'pending_review');
      delistRequestSkills = allSkills.filter(s => s.marketplace_status === 'pending_delist');
      updateRequestSkills = allSkills.filter(s => s.marketplace_status === 'pending_update');
      if (!canReviewInternal && canReviewMarketplace) activeQueue = 'marketplace';
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  onMount(loadData);

  function skillDate(skill) {
    const raw = skill.created || skill.created_at;
    if (!raw) return $_('skills.unknown');
    const d = new Date(raw);
    return Number.isNaN(d.getTime()) ? $_('skills.unknown') : d.toLocaleDateString();
  }

  async function handleMarketplaceApprove(skillId, skillName) {
    try {
      await api.marketplaceReviewApprove(skillId);
      marketplaceSkills = marketplaceSkills.filter(s => s.id !== skillId);
    } catch (e) {
      // error handled by global error handler
    }
  }

  async function handleMarketplaceReject(skillId, skillName) {
    try {
      await api.marketplaceReviewReject(skillId);
      marketplaceSkills = marketplaceSkills.filter(s => s.id !== skillId);
    } catch (e) {
      // error handled by global error handler
    }
  }

  async function handleApproveDelist(skillId, skillName) {
    try {
      await api.marketplaceApproveDelist(skillId);
      delistRequestSkills = delistRequestSkills.filter(s => s.id !== skillId);
    } catch (e) {
      // error handled by global error handler
    }
  }

  async function handleRejectDelist(skillId, skillName) {
    try {
      await api.marketplaceRejectDelist(skillId);
      delistRequestSkills = delistRequestSkills.filter(s => s.id !== skillId);
    } catch (e) {
      // error handled by global error handler
    }
  }

  async function handleApproveUpdate(skillId, skillName) {
    try {
      await api.marketplaceApproveUpdate(skillId);
      updateRequestSkills = updateRequestSkills.filter(s => s.id !== skillId);
    } catch (e) {
      // error handled by global error handler
    }
  }

  async function handleRejectUpdate(skillId, skillName) {
    try {
      await api.marketplaceRejectUpdate(skillId);
      updateRequestSkills = updateRequestSkills.filter(s => s.id !== skillId);
    } catch (e) {
      // error handled by global error handler
    }
  }
</script>

<div class="p-8">
  <div class="page-header flex items-center justify-between">
    <div>
      <h1 class="text-[28px] font-extrabold text-gray-800 tracking-tight">{$_('review.title')}</h1>
      <p class="text-gray-500 text-sm mt-1.5 font-medium">{$_('review.description')}</p>
    </div>
    <div class="flex items-center gap-3">
      {#if canReviewInternal && skills.length > 0}
        <span class="inline-flex items-center gap-1.5 px-3.5 py-2 bg-amber-50 text-amber-700 rounded-xl text-sm font-semibold ring-1 ring-amber-600/20">
          <span class="w-1.5 h-1.5 rounded-full bg-amber-500 pulse-dot"></span>
          {$_('review.internal')}: {skills.length}
        </span>
      {/if}
      {#if canReviewMarketplace && marketplaceSkills.length > 0}
        <span class="inline-flex items-center gap-1.5 px-3.5 py-2 bg-blue-50 text-blue-700 rounded-xl text-sm font-semibold ring-1 ring-blue-600/20">
          <span class="w-1.5 h-1.5 rounded-full bg-blue-500 pulse-dot"></span>
          {$_('review.market')}: {marketplaceSkills.length}
        </span>
      {/if}
      {#if canReviewMarketplace && delistRequestSkills.length > 0}
        <span class="inline-flex items-center gap-1.5 px-3.5 py-2 bg-orange-50 text-orange-700 rounded-xl text-sm font-semibold ring-1 ring-orange-600/20">
          <span class="w-1.5 h-1.5 rounded-full bg-orange-500 pulse-dot"></span>
          {$_('review.delist')}: {delistRequestSkills.length}
        </span>
      {/if}
      {#if canReviewMarketplace && updateRequestSkills.length > 0}
        <span class="inline-flex items-center gap-1.5 px-3.5 py-2 bg-purple-50 text-purple-700 rounded-xl text-sm font-semibold ring-1 ring-purple-600/20">
          <span class="w-1.5 h-1.5 rounded-full bg-purple-500 pulse-dot"></span>
          {$_('review.updates')}: {updateRequestSkills.length}
        </span>
      {/if}
    </div>
  </div>

  <!-- Queue tabs -->
  {#if canReviewInternal || canReviewMarketplace}
    <div class="flex gap-2 mb-6">
      {#if canReviewInternal}
      <button
        on:click={() => activeQueue = 'internal'}
        class="px-4 py-2 text-sm font-semibold rounded-xl transition-all duration-200 {activeQueue === 'internal' ? 'bg-amber-500 text-white shadow-sm shadow-amber-500/20' : 'bg-gray-100 text-gray-600 hover:bg-gray-200'}"
      >
        {$_('review.internalReview')} ({skills.length})
      </button>
      {/if}
      {#if canReviewMarketplace}
      <button
        on:click={() => activeQueue = 'marketplace'}
        class="px-4 py-2 text-sm font-semibold rounded-xl transition-all duration-200 {activeQueue === 'marketplace' ? 'bg-blue-500 text-white shadow-sm shadow-blue-500/20' : 'bg-gray-100 text-gray-600 hover:bg-gray-200'}"
      >
        {$_('review.marketplaceReview')} ({marketplaceSkills.length})
      </button>
      <button
        on:click={() => activeQueue = 'delist'}
        class="px-4 py-2 text-sm font-semibold rounded-xl transition-all duration-200 {activeQueue === 'delist' ? 'bg-orange-500 text-white shadow-sm shadow-orange-500/20' : 'bg-gray-100 text-gray-600 hover:bg-gray-200'}"
      >
        {$_('review.delistRequests')} ({delistRequestSkills.length})
      </button>
      <button
        on:click={() => activeQueue = 'update'}
        class="px-4 py-2 text-sm font-semibold rounded-xl transition-all duration-200 {activeQueue === 'update' ? 'bg-purple-500 text-white shadow-sm shadow-purple-500/20' : 'bg-gray-100 text-gray-600 hover:bg-gray-200'}"
      >
        {$_('review.pendingUpdates')} ({updateRequestSkills.length})
      </button>
      {/if}
    </div>
  {/if}

  {#if loading}
    <LoadingSpinner />
  {:else if error}
    <div class="bg-rose-50 border border-rose-100 text-rose-600 px-5 py-4 rounded-2xl text-sm font-medium">{error}</div>
  {:else}
    <!-- Internal Review Queue -->
    {#if activeQueue === 'internal'}
      {#if !canReviewInternal}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPermissionInternal')} />
        </div>
      {:else if skills.length === 0}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPendingInternal')} />
        </div>
      {:else}
        <div class="mb-4">
          <input
            type="text"
            bind:value={reviewSearch}
            on:input={() => (pageOffset = 0)}
            placeholder={$_('common.searchPlaceholder')}
            class="w-full max-w-xs px-4 py-2.5 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
          />
        </div>
        <div class="space-y-4">
          {#each pagedSkills as skill (skill.id)}
            <div class="bg-white rounded-xl border border-gray-200 shadow-card p-6">
              <div class="flex items-center justify-between">
                <div>
                  <h3 class="text-lg font-bold text-gray-800">{skill.name}</h3>
                  <p class="text-sm text-gray-500 mt-1">{skill.description || $_('marketplace.noDescription')}</p>
                  <div class="flex items-center gap-3 mt-3 text-xs text-gray-400">
                    <span>{$_('review.version')} {skill.version || '1.0.0'}</span>
                    <span>{$_('review.by')} {skill.author_name || skill.author_agent_id || $_('skills.unknown')}</span>
                    <span>{skillDate(skill)}</span>
                  </div>
                  {#if skill.tags && skill.tags.length > 0}
                    <div class="flex gap-1.5 mt-2 flex-wrap">
                      {#each skill.tags as tag}
                        <span class="px-2 py-0.5 bg-gray-100 text-gray-600 rounded-md text-xs font-medium">{tag}</span>
                      {/each}
                    </div>
                  {/if}
                </div>
                <div class="flex items-center gap-2 flex-shrink-0">
                  <ReviewActions {skill} on:action-complete={loadData} />
                </div>
              </div>
            </div>
          {/each}
        </div>
        <Pagination
          total={filteredSkills.length}
          limit={PAGE_SIZE}
          offset={pageOffset}
          loading={loading}
          unit="条"
          onChange={(next) => (pageOffset = next)}
        />
      {/if}
    {:else if activeQueue === 'marketplace'}
      <!-- Marketplace Review Queue -->
      {#if !canReviewMarketplace}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPermissionMarketplace')} />
        </div>
      {:else if marketplaceSkills.length === 0}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPendingMarketplace')} />
        </div>
      {:else}
        <div class="mb-4">
          <input
            type="text"
            bind:value={reviewSearch}
            on:input={() => (pageOffset = 0)}
            placeholder={$_('common.searchPlaceholder')}
            class="w-full max-w-xs px-4 py-2.5 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
          />
        </div>
        <div class="space-y-4">
          {#each pagedMarketplaceSkills as skill (skill.id)}
            <div class="bg-white rounded-xl border border-gray-200 shadow-card p-6">
              <div class="flex items-center justify-between">
                <div>
                  <h3 class="text-lg font-bold text-gray-800">{skill.name}</h3>
                  <p class="text-sm text-gray-500 mt-1">{skill.description || $_('review.noDescription')}</p>
                  <div class="flex items-center gap-3 mt-3 text-xs text-gray-400">
                    <span>v{skill.version || '1.0.0'}</span>
                    <span>{$_('review.by')} {skill.author_name || $_('review.unknown')}</span>
                    <span>{skillDate(skill)}</span>
                  </div>
                  {#if skill.tags && skill.tags.length > 0}
                    <div class="flex gap-1.5 mt-2 flex-wrap">
                      {#each skill.tags as tag}
                        <span class="px-2 py-0.5 bg-gray-100 text-gray-600 rounded-md text-xs font-medium">{tag}</span>
                      {/each}
                    </div>
                  {/if}
                </div>
                <div class="flex items-center gap-2">
                  <a
                    href={`/skills/${skill.id}`}
                    class="px-3 py-1.5 text-xs font-semibold bg-gray-100 text-gray-600 rounded-lg hover:bg-gray-200 transition-colors"
                  >
                    {$_('review.view')}
                  </a>
                  <button
                    on:click={() => handleMarketplaceApprove(skill.id, skill.name)}
                    class="px-4 py-1.5 text-xs font-semibold bg-emerald-500 text-white rounded-lg hover:bg-emerald-600 transition-all duration-200 shadow-sm shadow-emerald-500/20 active:scale-[0.97]"
                  >
                    {$_('review.approved')}
                  </button>
                  <button
                    on:click={() => handleMarketplaceReject(skill.id, skill.name)}
                    class="px-4 py-1.5 text-xs font-semibold bg-rose-500 text-white rounded-lg hover:bg-rose-600 transition-all duration-200 shadow-sm shadow-rose-500/20 active:scale-[0.97]"
                  >
                    {$_('review.rejected')}
                  </button>
                </div>
              </div>
            </div>
          {/each}
        </div>
        <Pagination
          total={filteredMarketplaceSkills.length}
          limit={PAGE_SIZE}
          offset={pageOffset}
          loading={loading}
          unit="条"
          onChange={(next) => (pageOffset = next)}
        />
      {/if}
    {:else if activeQueue === 'delist'}
      <!-- Delist Request Queue -->
      {#if !canReviewMarketplace}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPermissionDelist')} />
        </div>
      {:else if delistRequestSkills.length === 0}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPendingDelist')} />
        </div>
      {:else}
        <div class="mb-4">
          <input
            type="text"
            bind:value={reviewSearch}
            on:input={() => (pageOffset = 0)}
            placeholder={$_('common.searchPlaceholder')}
            class="w-full max-w-xs px-4 py-2.5 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
          />
        </div>
        <div class="space-y-4">
          {#each pagedDelistSkills as skill (skill.id)}
            <div class="bg-white rounded-xl border border-gray-200 shadow-card p-6">
              <div class="flex items-center justify-between">
                <div>
                  <h3 class="text-lg font-bold text-gray-800">{skill.name}</h3>
                  <p class="text-sm text-gray-500 mt-1">{skill.description || $_('review.noDescription')}</p>
                  <div class="flex items-center gap-3 mt-3 text-xs text-gray-400">
                    <span>v{skill.version || '1.0.0'}</span>
                    <span>{$_('review.by')} {skill.author_name || $_('review.unknown')}</span>
                    <span>{skillDate(skill)}</span>
                  </div>
                  <div class="mt-2">
                    <span class="inline-flex items-center gap-1.5 px-2.5 py-1 text-xs font-semibold rounded-full bg-orange-50 text-orange-600 ring-1 ring-orange-600/20">
                      <span class="w-1.5 h-1.5 rounded-full bg-orange-500 pulse-dot"></span>
                      {$_('review.delistRequestLabel')}
                    </span>
                  </div>
                  {#if skill.marketplace_delist_reason}
                    <p class="text-sm text-orange-600 mt-2 bg-orange-50 px-3 py-1.5 rounded-lg">{$_('review.delistReason')}：{skill.marketplace_delist_reason}</p>
                  {/if}
                  {#if skill.tags && skill.tags.length > 0}
                    <div class="flex gap-1.5 mt-2 flex-wrap">
                      {#each skill.tags as tag}
                        <span class="px-2 py-0.5 bg-gray-100 text-gray-600 rounded-md text-xs font-medium">{tag}</span>
                      {/each}
                    </div>
                  {/if}
                </div>
                <div class="flex items-center gap-2">
                  <a
                    href={`/skills/${skill.id}`}
                    class="px-3 py-1.5 text-xs font-semibold bg-gray-100 text-gray-600 rounded-lg hover:bg-gray-200 transition-colors"
                  >
                    {$_('review.view')}
                  </a>
                  <button
                    on:click={() => handleApproveDelist(skill.id, skill.name)}
                    class="px-4 py-1.5 text-xs font-semibold bg-emerald-500 text-white rounded-lg hover:bg-emerald-600 transition-all duration-200 shadow-sm shadow-emerald-500/20 active:scale-[0.97]"
                  >
                    {$_('review.approveDelist')}
                  </button>
                  <button
                    on:click={() => handleRejectDelist(skill.id, skill.name)}
                    class="px-4 py-1.5 text-xs font-semibold bg-rose-500 text-white rounded-lg hover:bg-rose-600 transition-all duration-200 shadow-sm shadow-rose-500/20 active:scale-[0.97]"
                  >
                    {$_('review.rejected')}
                  </button>
                </div>
              </div>
            </div>
          {/each}
        </div>
        <Pagination
          total={filteredDelistSkills.length}
          limit={PAGE_SIZE}
          offset={pageOffset}
          loading={loading}
          unit="条"
          onChange={(next) => (pageOffset = next)}
        />
      {/if}
    {:else if activeQueue === 'update'}
      <!-- Pending Updates Queue -->
      {#if !canReviewMarketplace}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPermissionUpdates')} />
        </div>
      {:else if updateRequestSkills.length === 0}
        <div class="bg-white rounded-xl border border-gray-200 shadow-card">
          <EmptyState message={$_('review.noPendingUpdates')} />
        </div>
      {:else}
        <div class="mb-4">
          <input
            type="text"
            bind:value={reviewSearch}
            on:input={() => (pageOffset = 0)}
            placeholder={$_('common.searchPlaceholder')}
            class="w-full max-w-xs px-4 py-2.5 border border-gray-200 rounded-xl text-sm input-focus outline-none font-medium bg-white text-gray-900"
          />
        </div>
        <div class="space-y-4">
          {#each pagedUpdateSkills as skill (skill.id)}
            <div class="bg-white rounded-xl border border-gray-200 shadow-card p-6">
              <div class="flex items-start justify-between">
                <div class="flex-1">
                  <h3 class="text-lg font-bold text-gray-800">{skill.name}</h3>
                  <p class="text-sm text-gray-500 mt-1">{skill.description || $_('review.noDescription')}</p>
                  <div class="flex items-center gap-3 mt-3 text-xs text-gray-400">
                    <span>v{skill.version || '1.0.0'}</span>
                    <span>{$_('review.by')} {skill.author_name || $_('review.unknown')}</span>
                    <span>{skillDate(skill)}</span>
                  </div>
                  <div class="mt-2">
                    <span class="inline-flex items-center gap-1.5 px-2.5 py-1 text-xs font-semibold rounded-full bg-purple-50 text-purple-600 ring-1 ring-purple-600/20">
                      <span class="w-1.5 h-1.5 rounded-full bg-purple-500 pulse-dot"></span>
                      Content Update
                    </span>
                  </div>

                  <!-- Draft content diff -->
                  {#if skill.draft_content}
                    <div class="mt-4 p-4 bg-gray-50 rounded-xl border border-gray-100">
                      <h4 class="text-xs font-semibold text-gray-500 uppercase tracking-wider mb-3">{$_('review.pendingChanges')}</h4>
                      <div class="space-y-3">
                        {#if skill.draft_content.description}
                          <div>
                            <span class="text-[11px] font-semibold text-gray-400 uppercase">{$_('common.description')}</span>
                            <div class="mt-1 grid grid-cols-2 gap-2">
                              <div class="p-2 bg-rose-50 rounded-lg border border-rose-100">
                                <div class="text-[10px] text-rose-400 font-medium mb-0.5">{$_('review.current')}</div>
                                <div class="text-xs text-gray-700 line-clamp-3">{skill.description || '-'}</div>
                              </div>
                              <div class="p-2 bg-emerald-50 rounded-lg border border-emerald-100">
                                <div class="text-[10px] text-emerald-500 font-medium mb-0.5">{$_('review.updateTo')}</div>
                                <div class="text-xs text-gray-700 line-clamp-3">{skill.draft_content.description}</div>
                              </div>
                            </div>
                          </div>
                        {/if}
                        {#if skill.draft_content.tags}
                          <div>
                            <span class="text-[11px] font-semibold text-gray-400 uppercase">{$_('skills.table.tags')}</span>
                            <div class="mt-1 grid grid-cols-2 gap-2">
                              <div class="p-2 bg-rose-50 rounded-lg border border-rose-100">
                                <div class="text-[10px] text-rose-400 font-medium mb-0.5">{$_('review.current')}</div>
                                <div class="flex gap-1 flex-wrap">
                                  {#each (skill.tags || []) as t}
                                    <span class="px-1.5 py-0.5 bg-rose-100 text-rose-700 rounded text-[10px] font-medium">{t}</span>
                                  {/each}
                                </div>
                              </div>
                              <div class="p-2 bg-emerald-50 rounded-lg border border-emerald-100">
                                <div class="text-[10px] text-emerald-500 font-medium mb-0.5">{$_('review.updateTo')}</div>
                                <div class="flex gap-1 flex-wrap">
                                  {#each skill.draft_content.tags as t}
                                    <span class="px-1.5 py-0.5 bg-emerald-100 text-emerald-700 rounded text-[10px] font-medium">{t}</span>
                                  {/each}
                                </div>
                              </div>
                            </div>
                          </div>
                        {/if}
                        {#if skill.draft_content.content}
                          <div>
                            <span class="text-[11px] font-semibold text-gray-400 uppercase">{$_('review.contentUpdate')}</span>
                            <div class="mt-1 grid grid-cols-2 gap-2">
                              <div class="p-2 bg-rose-50 rounded-lg border border-rose-100">
                                <div class="text-[10px] text-rose-400 font-medium mb-0.5">{$_('review.current')} (200 chars)</div>
                                <pre class="text-[10px] text-gray-700 whitespace-pre-wrap font-mono max-h-32 overflow-y-auto">{skill.content?.substring(0, 200) || '-'}</pre>
                              </div>
                              <div class="p-2 bg-emerald-50 rounded-lg border border-emerald-100">
                                <div class="text-[10px] text-emerald-500 font-medium mb-0.5">{$_('review.updateTo')} (200 chars)</div>
                                <pre class="text-[10px] text-gray-700 whitespace-pre-wrap font-mono max-h-32 overflow-y-auto">{skill.draft_content.content?.substring(0, 200) || '-'}</pre>
                              </div>
                            </div>
                          </div>
                        {/if}
                      </div>
                    </div>
                  {:else}
                    <div class="mt-3 text-xs text-gray-400 italic">{$_('review.noSpecificChanges')}</div>
                  {/if}
                </div>
                <div class="flex items-center gap-2 flex-shrink-0 ml-4">
                  <a
                    href={`/skills/${skill.id}`}
                    class="px-3 py-1.5 text-xs font-semibold bg-gray-100 text-gray-600 rounded-lg hover:bg-gray-200 transition-colors"
                  >
                    {$_('review.view')}
                  </a>
                  <button
                    on:click={() => handleApproveUpdate(skill.id, skill.name)}
                    class="px-4 py-1.5 text-xs font-semibold bg-emerald-500 text-white rounded-lg hover:bg-emerald-600 transition-all duration-200 shadow-sm shadow-emerald-500/20 active:scale-[0.97]"
                  >
                    {$_('review.approveUpdate')}
                  </button>
                  <button
                    on:click={() => handleRejectUpdate(skill.id, skill.name)}
                    class="px-4 py-1.5 text-xs font-semibold bg-rose-500 text-white rounded-lg hover:bg-rose-600 transition-all duration-200 shadow-sm shadow-rose-500/20 active:scale-[0.97]"
                  >
                    {$_('review.rejected')}
                  </button>
                </div>
              </div>
            </div>
          {/each}
        </div>
        <Pagination
          total={filteredUpdateSkills.length}
          limit={PAGE_SIZE}
          offset={pageOffset}
          loading={loading}
          unit="条"
          onChange={(next) => (pageOffset = next)}
        />
      {/if}
    {/if}
  {/if}
</div>