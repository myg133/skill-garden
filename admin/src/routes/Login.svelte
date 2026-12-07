<script>
  import { onMount } from 'svelte';
  import { auth, selectedNav } from '../stores/auth.js';
  import { permissionStore } from '../stores/permission.js';
  import { api } from '../lib/api.js';
  import { navigate, link } from 'svelte-routing';
  import { _ } from 'svelte-i18n';

  let username = '';
  let password = '';
  let error = '';
  let loading = false;
  let showPassword = false;
  let providers = [];
  let ssoLoading = false;

  let tenantSlug = new URLSearchParams(window.location.search).get('tenant') || 'default';
  let tenantInput = tenantSlug;

  async function loadProviders() {
    try {
      const res = await api.listSsoProviders(tenantSlug);
      providers = res.providers || [];
    } catch {
      providers = [];
    }
  }

  function applyTenant() {
    const next = (tenantInput || '').trim() || 'default';
    if (next === tenantSlug) return;
    tenantSlug = next;
    const url = new URL(window.location.href);
    if (next === 'default') {
      url.searchParams.delete('tenant');
    } else {
      url.searchParams.set('tenant', next);
    }
    history.replaceState({}, '', url);
    loadProviders();
  }

  onMount(async () => {
    const params = new URLSearchParams(window.location.search);
    const token = params.get('token');
    if (token) {
      params.delete('token');
      const clean = `${window.location.pathname}${params.toString() ? `?${params}` : ''}`;
      history.replaceState({}, '', clean);
      await completeSsoLogin(token);
      return;
    }
    await loadProviders();
  });

  async function completeSsoLogin(token) {
    ssoLoading = true;
    error = '';
    try {
      auth.login(token, '', false);
      const meRes = await api.getMe();
      const user = meRes.user || meRes.data || meRes;
      const is_admin_user = !!user.is_admin;
      permissionStore.initFromLogin(user);
      auth.login(token, user.username || user.name || '', is_admin_user);
      await permissionStore.refresh();
      $selectedNav = is_admin_user ? '/stats' : '/user';
      navigate($selectedNav, { replace: true });
    } catch (e) {
      auth.logout();
      error = e.message || 'SSO login failed';
    } finally {
      ssoLoading = false;
    }
  }

  function startSso(provider) {
    const redirectTo = `/login?tenant=${encodeURIComponent(tenantSlug)}`;
    window.location.href = `/api/v1/auth/sso/${provider}/start?tenant=${encodeURIComponent(tenantSlug)}&redirect_to=${encodeURIComponent(redirectTo)}`;
  }

  function startSaml() {
    const redirectTo = `/login?tenant=${encodeURIComponent(tenantSlug)}`;
    window.location.href = `/api/v1/auth/sso/saml/${encodeURIComponent(tenantSlug)}/start?redirect_to=${encodeURIComponent(redirectTo)}`;
  }

  async function handleLogin() {
    if (!username || !password) {
      error = $_('auth.pleaseFillAllFields');
      return;
    }
    loading = true;
    error = '';
    try {
      const res = await api.adminLogin(username, password);
      const user = res.user || {};
      const is_admin_user = user.is_admin || false;
      
      // 初始化权限 store
      permissionStore.initFromLogin(user);
      
      // auth store（token 写入 localStorage，api 模块后续请求会携带）
      auth.login(res.token, user.username || username, is_admin_user);
      
      // 立即从服务端拉取完整权限码（如 org:read、group:read），避免 Nav 因权限不全隐藏菜单
      // App.svelte 的 onMount 只在首次挂载执行，登录页挂载时尚未认证会跳过 refresh
      await permissionStore.refresh();
      
      // 检查是否有保存的回跳路径
      const redirectPath = localStorage.getItem('login_redirect');
      if (redirectPath) {
        localStorage.removeItem('login_redirect');
        $selectedNav = redirectPath;
        navigate(redirectPath, { replace: true });
      } else if (is_admin_user) {
        $selectedNav = '/stats';
        navigate('/stats', { replace: true });
      } else {
        $selectedNav = '/user';
        navigate('/user', { replace: true });
      }
    } catch (e) {
      error = e.message || $_('auth.loginFailed');
    } finally {
      loading = false;
    }
  }
</script>

<div class="min-h-screen relative overflow-hidden flex items-center justify-center p-6" style="background: linear-gradient(135deg, #dbeafe 0%, #e0f2fe 50%, #f8fafc 100%);">
  <div class="absolute inset-0 bg-dot-pattern opacity-40"></div>

  <div class="absolute top-1/4 -left-24 w-80 h-80 rounded-full bg-purple-400/15 blur-3xl"></div>
  <div class="absolute bottom-1/4 -right-24 w-96 h-96 rounded-full bg-indigo-400/12 blur-3xl"></div>
  <div class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[520px] h-[520px] rounded-full bg-violet-400/8 blur-3xl"></div>

  <div class="max-w-[420px] w-full relative slide-up">
    <div class="text-center mb-8">
      <img src="/images/logo.png?v=2" alt="SkillGarden" class="w-20 h-20 rounded-2xl mb-5 shadow-glow float-anim mx-auto block" />
      <h1 class="text-[28px] font-extrabold text-surface-800 tracking-tight">SkillGarden</h1>
      <p class="text-surface-500 text-sm mt-2 font-medium">{$_('auth.signInToContinue')}</p>
    </div>

    <div class="bg-white/90 backdrop-blur-xl rounded-2xl shadow-elevated-lg p-8 border border-surface-200/60 ring-1 ring-brand-500/5">
      <div class="mb-5">
        <label for="tenant" class="block text-xs font-semibold text-surface-500 uppercase tracking-wider mb-2">Organization</label>
        <div class="flex gap-2">
          <input
            id="tenant"
            type="text"
            bind:value={tenantInput}
            on:blur={applyTenant}
            on:keydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); applyTenant(); } }}
            placeholder="default"
            class="flex-1 px-4 py-2.5 border border-surface-200 rounded-xl text-sm text-surface-900 input-focus outline-none font-medium bg-white placeholder:text-surface-400"
          />
          <button
            type="button"
            on:click={applyTenant}
            class="px-3 py-2.5 rounded-xl border border-surface-200 bg-white text-xs font-semibold text-surface-600 hover:bg-surface-50 transition-colors"
          >
            Apply
          </button>
        </div>
        {#if providers.length === 0}
          <p class="text-[11px] text-surface-400 mt-2">No SSO is configured for this organization.</p>
        {/if}
      </div>

      <form on:submit|preventDefault={handleLogin} class="space-y-5">
        <div>
          <label for="username" class="block text-xs font-semibold text-surface-500 uppercase tracking-wider mb-2">{$_('auth.username')}</label>
          <div class="relative">
            <svg class="absolute left-3.5 top-1/2 -translate-y-1/2 w-4 h-4 text-surface-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M16 7a4 4 0 11-8 0 4 4 0 018 0zM12 14a7 7 0 00-7 7h14a7 7 0 00-7-7z"/>
            </svg>
            <input
              id="username"
              type="text"
              bind:value={username}
              placeholder={$_('auth.enterUsername')}
              class="w-full pl-10 pr-4 py-3 border border-surface-200 rounded-xl text-sm text-surface-900 input-focus outline-none font-medium bg-white placeholder:text-surface-400"
            />
          </div>
        </div>

        <div>
          <label for="password" class="block text-xs font-semibold text-surface-500 uppercase tracking-wider mb-2">{$_('auth.password')}</label>
          <div class="relative">
            <svg class="absolute left-3.5 top-1/2 -translate-y-1/2 w-4 h-4 text-surface-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M12 15v2m-6 4h12a2 2 0 002-2v-6a2 2 0 00-2-2H6a2 2 0 00-2 2v6a2 2 0 002 2zm10-10V7a4 4 0 00-8 0v4h8z"/>
            </svg>
            {#if showPassword}
            <input
              id="password"
              type="text"
              bind:value={password}
              placeholder={$_('auth.enterPassword')}
              class="w-full pl-10 pr-12 py-3 border border-surface-200 rounded-xl text-sm text-surface-900 input-focus outline-none font-medium bg-white placeholder:text-surface-400"
            />
            {:else}
            <input
              id="password"
              type="password"
              bind:value={password}
              placeholder={$_('auth.enterPassword')}
              class="w-full pl-10 pr-12 py-3 border border-surface-200 rounded-xl text-sm text-surface-900 input-focus outline-none font-medium bg-white placeholder:text-surface-400"
            />
            {/if}
            <button
              type="button"
              on:click={() => showPassword = !showPassword}
              class="absolute right-3 top-1/2 -translate-y-1/2 p-1 rounded-lg hover:bg-surface-100 transition-colors text-surface-400 hover:text-surface-600"
              tabindex="-1"
            >
              {#if showPassword}
                <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M13.875 18.825A10.05 10.05 0 0112 19c-4.478 0-8.268-2.943-9.543-7a9.97 9.97 0 011.563-3.029m5.858.908a3 3 0 114.243 4.243M15 12a3 3 0 01-3 3m0 0l-6 6m6-6l6 6"/>
                </svg>
              {:else}
                <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M15 12a3 3 0 11-6 0 3 3 0 016 0z"/>
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M2.458 12C3.732 7.943 7.523 5 12 5c4.478 0 8.268 2.943 9.542 7-1.274 4.057-5.064 7-9.542 7-4.477 0-8.268-2.943-9.542-7z"/>
                </svg>
              {/if}
            </button>
          </div>
        </div>

        {#if error}
          <div class="text-rose-600 text-sm font-medium bg-rose-50 px-4 py-3 rounded-xl border border-rose-100">
            {error}
          </div>
        {/if}

        <button
          type="submit"
          disabled={loading}
          class="w-full py-3 rounded-xl font-semibold text-sm flex items-center justify-center gap-2 shadow-lg transition-all duration-300"
          style="background: linear-gradient(135deg, #4f46e5, #3730a3); border: none; cursor: pointer;"
          class:opacity-60={loading}
          class:cursor-not-allowed={loading}
        >
          {#if loading}
            <svg class="w-4 h-4 animate-spin" fill="none" viewBox="0 0 24 24">
              <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"/>
              <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4z"/>
            </svg>
            {$_('auth.signingIn')}
          {:else}
            {$_('auth.signIn')}
          {/if}
        </button>
      </form>

      {#if providers.length > 0}
        <div class="mt-6 pt-6 border-t border-surface-200">
          <p class="text-center text-xs font-semibold text-surface-400 uppercase tracking-wider mb-3">Continue with SSO</p>
          <div class="space-y-2">
            {#each providers as provider (provider.provider)}
              <button
                type="button"
                on:click={() => provider.provider === 'saml' ? startSaml() : startSso(provider.provider)}
                disabled={ssoLoading}
                class="w-full py-2.5 rounded-xl border border-surface-200 bg-white text-sm font-semibold text-surface-700 hover:bg-surface-50 transition-colors disabled:opacity-50"
              >
                {provider.display_name && provider.display_name !== provider.provider ? provider.display_name : (provider.provider === "saml" ? "SAML 2.0" : provider.provider.toUpperCase())}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <p class="text-center text-surface-500 text-sm mt-5 font-medium">
      {$_('auth.dontHaveAccount')} <a href="/register" use:link class="text-brand-600 hover:text-brand-700 font-semibold">{$_('auth.register')}</a>
    </p>

    <p class="text-center text-surface-500 text-xs mt-6 font-medium">
      {$_('app.name')} {$_('app.version')}
    </p>
  </div>
</div>