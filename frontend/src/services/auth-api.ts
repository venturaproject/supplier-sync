import { requestJson } from "../lib/http";
import type { Account } from "../domain/models";

export const authApi = {
  currentAccount: () => requestJson<Account>("/api/v1/auth/me"),
  signIn: (email: string, password: string) => requestJson<Account>("/api/v1/auth/login", {
    method: "POST",
    body: JSON.stringify({ email, password }),
  }),
  signOut: () => requestJson<void>("/api/v1/auth/logout", { method: "POST" }),
  changePassword: (currentPassword: string, newPassword: string) => requestJson<void>("/api/v1/auth/password", {
    method: "POST",
    body: JSON.stringify({ current_password: currentPassword, new_password: newPassword }),
  }),
};
