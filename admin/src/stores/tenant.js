import { writable, derived } from 'svelte/store';

const STORAGE_KEY = 'selected_tenant';

function loadSelected() {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    return saved ? JSON.parse(saved) : null;
  } catch {
    return null;
  }
}

function saveSelected(value) {
  try {
    if (value) {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
    } else {
      localStorage.removeItem(STORAGE_KEY);
    }
  } catch {
    // ignore storage failures
  }
}

/** null = 全部可用租户（当前角色范围内的聚合视图） */
export const selectedTenant = writable(loadSelected());

selectedTenant.subscribe(value => saveSelected(value));

export const availableTenants = writable([]);

export const selectedTenantId = derived(selectedTenant, $t => $t?.id || null);
export const hasTenantContext = derived(selectedTenant, $t => !!$t?.id);

export function selectTenant(tenant) {
  selectedTenant.set(tenant ? { id: tenant.id, name: tenant.name, slug: tenant.slug } : null);
}
