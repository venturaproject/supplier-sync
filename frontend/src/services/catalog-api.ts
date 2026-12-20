import { requestJson } from "../lib/http";
import type { ProductAlert, ProductChange, ProductPage, SupplierProvider, SupplierSource, SyncRun } from "../domain/models";

export const catalogApi = {
  listSources: () => requestJson<SupplierSource[]>("/api/v1/sources"),
  saveSource: (source: {
    id?: string;
    name: string;
    provider: SupplierProvider;
    enabled: boolean;
    sync_interval_minutes: number | null;
    credential_username: string;
    credential_token: string;
    clear_token: boolean;
  }) => requestJson<SupplierSource>(
    source.id ? `/api/v1/sources/${encodeURIComponent(source.id)}` : "/api/v1/sources",
    { method: source.id ? "PATCH" : "POST", body: JSON.stringify(source) },
  ),
  deleteSource: (id: string) => requestJson<void>(`/api/v1/sources/${encodeURIComponent(id)}`, { method: "DELETE" }),
  synchronize: (provider: SupplierProvider) => requestJson<{
    synced: number;
    created: number;
    updated: number;
    unchanged: number;
  }>(
    `/api/v1/sources/${encodeURIComponent(provider)}/sync`,
    { method: "POST" },
  ),
  listProducts: (limit: number, offset: number, query: string) => requestJson<ProductPage>(
    `/api/v1/products?limit=${limit}&offset=${offset}&q=${encodeURIComponent(query)}`,
  ),
  productHistory: (id: string) => requestJson<ProductChange[]>(
    `/api/v1/products/${encodeURIComponent(id)}/history`,
  ),
  productAlerts: (priceChangeThresholdPercent: number) => requestJson<ProductAlert[]>(
    `/api/v1/product-alerts?price_change_threshold_percent=${priceChangeThresholdPercent}`,
  ),
  listRuns: () => requestJson<SyncRun[]>("/api/v1/sync-runs"),
};
