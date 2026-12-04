/**
 * 组织角色常量与判定（纯函数，无 Svelte 依赖）
 *
 * 后端组织角色：owner / admin / reviewer / developer / member
 * （见 src/models/org_membership.rs），其中 owner、admin 为组织管理员。
 * org_admin 仅用于兼容旧数据/旧前端值。
 */
export const ORG_ADMIN_ROLES = ['owner', 'admin', 'org_admin'];

/** 判断给定组织角色是否具备组织管理员权限 */
export function isOrgAdminRole(role) {
  return typeof role === 'string' && ORG_ADMIN_ROLES.includes(role);
}
