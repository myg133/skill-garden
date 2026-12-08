<script>
  /**
   * 通用分页控件。
   *
   * 两种模式：
   *  - 知道总数：传 total，页码与「共 N 条」都准确
   *  - 不知道总数：传 hasMore（后端未返回 count 时用「本页是否满页」推断）
   */
  export let total = null;
  export let hasMore = null;
  export let limit = 20;
  export let offset = 0;
  export let loading = false;
  export let unit = '条';
  export let onChange = () => {};

  $: page = Math.floor(offset / limit) + 1;
  $: totalPages = total !== null ? Math.max(1, Math.ceil(total / limit)) : null;
  $: canPrev = offset > 0 && !loading;
  $: canNext = !loading && (total !== null ? page < totalPages : hasMore === true);

  function prev() {
    onChange(Math.max(0, offset - limit));
  }

  function next() {
    onChange(offset + limit);
  }
</script>

<div class="flex items-center justify-between mt-4 pt-3 border-t border-gray-100">
  <span class="text-xs text-gray-500">
    {#if total !== null}
      共 {total} {unit}
    {:else}
      第 {offset + 1}–{offset + limit} {unit}
    {/if}
  </span>

  <div class="flex items-center gap-1.5">
    <button
      type="button"
      on:click={prev}
      disabled={!canPrev}
      class="inline-flex items-center gap-1 px-3 py-1.5 text-xs font-semibold rounded-lg border border-gray-200 text-gray-600 bg-white transition-colors hover:bg-gray-50 hover:text-gray-900 hover:border-gray-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-white"
    >
      <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
      </svg>
      上一页
    </button>

    <span class="min-w-[84px] text-center text-xs font-medium text-gray-500 tabular-nums">
      {#if totalPages !== null}
        {page} / {totalPages} 页
      {:else}
        第 {page} 页
      {/if}
    </span>

    <button
      type="button"
      on:click={next}
      disabled={!canNext}
      class="inline-flex items-center gap-1 px-3 py-1.5 text-xs font-semibold rounded-lg border border-gray-200 text-gray-600 bg-white transition-colors hover:bg-gray-50 hover:text-gray-900 hover:border-gray-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-white"
    >
      下一页
      <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
      </svg>
    </button>
  </div>
</div>
