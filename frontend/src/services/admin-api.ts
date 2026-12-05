import { requestJson } from "../lib/http";
import type { AccessPermission, AccessRole, Account, UserActivity } from "../domain/models";

export const adminApi = {
  listUsers: () => requestJson<Account[]>("/api/v1/admin/users"),
  createUser: (values: { email: string; display_name: string; password: string }) =>
    requestJson<Account>("/api/v1/admin/users", { method: "POST", body: JSON.stringify(values) }),
  updateUser: (id: string, values: { display_name: string; email: string }) =>
    requestJson<Account>(`/api/v1/admin/users/${encodeURIComponent(id)}`, { method: "PATCH", body: JSON.stringify(values) }),
  setUserActive: (id: string, active: boolean) =>
    requestJson<void>(`/api/v1/admin/users/${encodeURIComponent(id)}/active`, { method: "PATCH", body: JSON.stringify({ active }) }),
  listRoles: () => requestJson<AccessRole[]>("/api/v1/admin/roles"),
  saveRole: (id: string | null, values: { name?: string; description: string; permissions: string[] }) =>
    requestJson<AccessRole>(`/api/v1/admin/roles${id ? `/${encodeURIComponent(id)}` : ""}`, {
      method: id ? "PATCH" : "POST",
      body: JSON.stringify(values),
    }),
  deleteRole: (id: string) => requestJson<void>(`/api/v1/admin/roles/${encodeURIComponent(id)}`, { method: "DELETE" }),
  listPermissions: () => requestJson<AccessPermission[]>("/api/v1/admin/permissions"),
  userRoles: (id: string) => requestJson<AccessRole[]>(`/api/v1/admin/users/${encodeURIComponent(id)}/roles`),
  assignUserRoles: (id: string, roleIds: string[]) =>
    requestJson<void>(`/api/v1/admin/users/${encodeURIComponent(id)}/roles`, { method: "PUT", body: JSON.stringify({ role_ids: roleIds }) }),
  userActivity: (id: string) => requestJson<{ items: UserActivity[]; total: number }>(
    `/api/v1/admin/users/${encodeURIComponent(id)}/activity`,
  ),
};
