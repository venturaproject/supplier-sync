import { requestJson } from "../lib/http";
import type { ApiClient } from "../domain/models";

export type CreatedApiClient = { client: ApiClient; secret: string };

export const apiClientsApi = {
  list: () => requestJson<ApiClient[]>("/api/v1/auth/api-clients"),
  scopes: () => requestJson<string[]>("/api/v1/auth/api-client-scopes"),
  create: (name: string, scopes: string[]) => requestJson<CreatedApiClient>("/api/v1/auth/api-clients", {
    method: "POST",
    body: JSON.stringify({ name, scopes }),
  }),
  revoke: (id: string) => requestJson<void>(`/api/v1/auth/api-clients/${encodeURIComponent(id)}`, { method: "DELETE" }),
};
