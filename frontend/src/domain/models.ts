export type Account = {
  id: string;
  email: string;
  display_name: string;
  role: "admin" | "user";
  active: boolean;
  created_at: string;
  roles: string[];
  permissions: string[];
};

export type SupplierProvider = "dummyjson" | "fakestore";

export type SupplierSource = {
  id: string;
  name: string;
  provider: SupplierProvider;
  enabled: boolean;
  sync_interval_minutes: number | null;
  credential_username: string | null;
  has_token: boolean;
  last_synced_at: string | null;
};

export type Product = {
  id: string;
  source_id: string;
  external_id: string;
  sku: string | null;
  title: string;
  description: string;
  brand: string | null;
  category: string;
  price_minor: number;
  currency: string;
  stock: number | null;
  updated_at: string;
};

export type ProductPage = { items: Product[]; total: number; limit: number; offset: number };

export type ProductChange = {
  id: string;
  product_id: string;
  is_initial: boolean;
  previous_price_minor: number | null;
  price_minor: number;
  previous_currency: string | null;
  currency: string;
  previous_stock: number | null;
  stock: number | null;
  changed_at: string;
};

export type ProductAlert = {
  change_id: string;
  product_id: string;
  source_id: string;
  source_name: string;
  external_id: string;
  product_title: string;
  kind: "price_increase" | "price_decrease" | "out_of_stock" | "back_in_stock";
  previous_price_minor: number | null;
  price_minor: number;
  previous_currency: string | null;
  currency: string;
  previous_stock: number | null;
  stock: number | null;
  changed_at: string;
};

export type SyncRun = {
  id: string;
  source_id: string;
  status: "running" | "succeeded" | "failed";
  started_at: string;
  finished_at: string | null;
  fetched_count: number;
  attempt_count: number;
  lease_expires_at: string | null;
  created_count: number | null;
  updated_count: number | null;
  unchanged_count: number | null;
  error_code: string | null;
};

export type AccessRole = {
  id: string;
  name: string;
  description: string;
  system: boolean;
  user_count: number;
  permissions: string[];
};

export type AccessPermission = { name: string; description: string; group_name: string };

export type UserActivity = {
  id: string;
  event_type: string;
  details: Record<string, unknown>;
  created_at: string;
  actor_display_name: string | null;
  actor_email: string | null;
};

export type ApiClient = {
  id: string;
  client_id: string;
  name: string;
  scopes: string[];
  active: boolean;
  created_at: string;
  last_used_at: string | null;
};
