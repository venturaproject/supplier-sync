import { useEffect, useMemo, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { getCoreRowModel, getPaginationRowModel, getSortedRowModel, useReactTable, type ColumnDef, type PaginationState, type SortingState, type Updater } from "@tanstack/react-table";
import { ArrowDownRight, ArrowUpRight, Bell, Check, CheckCircle2, ChevronDown, ChevronUp, Eye, History, LayoutDashboard, LoaderCircle, LogOut, Moon, Package, PackageCheck, PackageX, Pencil, Play, Plus, RefreshCw, Search, Settings, Store, Sun, Trash2, Users, XCircle } from "lucide-react";
import { Badge } from "../../badge";
import { DataTable } from "../../data-table";
import { AccountAvatar } from "../../account-avatar";
import { SidebarToggle, usePersistentSidebar } from "../../components/sidebar-controls";
import { Button } from "../../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../../components/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "../../components/ui/dialog";
import { Input } from "../../components/ui/input";
import { Label } from "../../components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../../components/ui/select";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "../../components/ui/tooltip";
import { t } from "../../i18n";
import { toast } from "sonner";
import type { Account, Product, ProductAlert, ProductChange, SupplierProvider, SyncRun } from "../../domain/models";
import { catalogApi } from "../../services/catalog-api";
import { authApi } from "../../services/auth-api";
import { isSupplierProvider, SOURCE_PROVIDER_OPTIONS } from "./source-providers";

function formatPrice(minor: number, currency: string): string {
  return new Intl.NumberFormat(undefined, { style: "currency", currency }).format(minor / 100);
}

function formatDate(value: string | null): string {
  return value ? new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(new Date(value)) : t("common.never");
}

function formatStock(value: number | null): string {
  return value === null ? t("products.unknownStock") : String(value);
}

function formatSyncDuration(startedAt: string, finishedAt: string | null): string {
  if (!finishedAt) return t("sync.durationPending");
  const totalSeconds = Math.max(
    0,
    Math.round((Date.parse(finishedAt) - Date.parse(startedAt)) / 1000),
  );
  if (totalSeconds < 60) {
    return t("sync.durationSeconds", { count: String(totalSeconds) });
  }
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  if (minutes < 60) {
    return t("sync.durationMinutes", {
      minutes: String(minutes),
      seconds: String(seconds),
    });
  }
  return t("sync.durationHours", {
    hours: String(Math.floor(minutes / 60)),
    minutes: String(minutes % 60),
  });
}

export function CatalogDashboard({ account, onLogout, section, onNavigate }: { account: Account; onLogout: () => void; section: "suppliers" | "products" | "executions" | "alerts"; onNavigate: (path: string) => void }) {
  const { collapsed, toggle: toggleSidebar } = usePersistentSidebar("supplier-admin-sidebar-collapsed");
  const [search, setSearch] = useState("");
  const [productPagination, setProductPagination] = useState<PaginationState>({ pageIndex: 0, pageSize: 20 });
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [sourceForm, setSourceForm] = useState<{
    id?: string;
    name: string;
    provider: SupplierProvider;
    enabled: boolean;
    sync_interval_minutes: number | null;
    credential_username: string;
    credential_token: string;
    clear_token: boolean;
    has_token: boolean;
  } | null>(null);
  const [executionSource, setExecutionSource] = useState("all");
  const [alertThreshold, setAlertThreshold] = useState(5);
  const [executionSorting, setExecutionSorting] = useState<SortingState>([]);
  const [errorRun, setErrorRun] = useState<SyncRun | null>(null);
  const [syncDialogOpen, setSyncDialogOpen] = useState(false);
  const [syncDialogSources, setSyncDialogSources] = useState<string[]>(["all"]);
  const [syncSourcesListOpen, setSyncSourcesListOpen] = useState(false);
  const [productSorting, setProductSorting] = useState<SortingState>([]);
  const [historyProduct, setHistoryProduct] = useState<Product | null>(null);
  const [theme, setTheme] = useState<"light" | "dark" | "system">(() => {
    const saved = localStorage.getItem("supplier-admin-theme");
    return saved === "dark" || saved === "system" ? saved : "light";
  });
  const [systemTheme, setSystemTheme] = useState<"light" | "dark">(() => matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
  const activeTheme = theme === "system" ? systemTheme : theme;
  const queryClient = useQueryClient();
  const searchInput = useRef<HTMLInputElement>(null);
  const sources = useQuery({ queryKey: ["sources"], queryFn: catalogApi.listSources });
  const products = useQuery({
    queryKey: ["products", search, productPagination.pageIndex, productPagination.pageSize],
    queryFn: () => catalogApi.listProducts(productPagination.pageSize, productPagination.pageIndex * productPagination.pageSize, search),
  });
  const productHistory = useQuery({
    queryKey: ["product-history", historyProduct?.id],
    queryFn: () => historyProduct
      ? catalogApi.productHistory(historyProduct.id)
      : Promise.resolve([] as ProductChange[]),
    enabled: historyProduct !== null,
  });
  const runs = useQuery({
    queryKey: ["sync-runs"],
    queryFn: catalogApi.listRuns,
    refetchInterval: section === "executions" ? 15_000 : false,
  });
  const productAlerts = useQuery({
    queryKey: ["product-alerts", alertThreshold],
    queryFn: () => catalogApi.productAlerts(alertThreshold),
    enabled: section === "alerts" && account.permissions.includes("catalog:read"),
    refetchInterval: section === "alerts" ? 30_000 : false,
  });
  const sync = useMutation({
    mutationFn: (provider: SupplierProvider) => catalogApi.synchronize(provider),
    onSuccess: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["products"] }),
        queryClient.invalidateQueries({ queryKey: ["product-history"] }),
        queryClient.invalidateQueries({ queryKey: ["sync-runs"] }),
        queryClient.invalidateQueries({ queryKey: ["sources"] }),
      ]);
    },
  });
  const saveSource = useMutation({
    mutationFn: () => {
      if (!sourceForm) throw new Error("source_form_unavailable");
      return catalogApi.saveSource(sourceForm);
    },
    onSuccess: async () => { setSourceForm(null); await queryClient.invalidateQueries({ queryKey: ["sources"] }); },
  });
  const removeSource = useMutation({
    mutationFn: (id: string) => catalogApi.deleteSource(id),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["sources"] }),
  });
  const startSelectedSyncs = async () => {
    const selectedSources = (sources.data ?? []).filter((source) =>
      source.enabled && (syncDialogSources.includes("all") || syncDialogSources.includes(source.id)),
    );
    if (selectedSources.length === 0) {
      toast.error(t("sync.noEnabledSources"));
      return;
    }
    const results = await Promise.allSettled(selectedSources.map((source) => sync.mutateAsync(source.provider)));
    setSyncDialogOpen(false);
    const failures = results.filter((result) => result.status === "rejected").length;
    if (failures === 0) toast.success(t("sync.manualSyncSuccess", { count: String(results.length) }));
    else toast.error(t("sync.manualSyncFailure", { failed: String(failures), total: String(results.length) }));
  };
  const toggleSyncDialogSource = (sourceId: string) => {
    if (sourceId === "all") {
      setSyncDialogSources(["all"]);
      setSyncSourcesListOpen(false);
      return;
    }
    const enabledIds = (sources.data ?? []).filter((source) => source.enabled).map((source) => source.id);
    const selected = syncDialogSources.includes("all") ? [] : syncDialogSources;
    const next = selected.includes(sourceId)
      ? selected.filter((id) => id !== sourceId)
      : [...selected, sourceId];
    setSyncDialogSources(next.length === enabledIds.length ? ["all"] : next);
  };
  const syncDialogSelectionLabel = syncDialogSources.includes("all")
    ? t("sync.allSources")
    : syncDialogSources.length === 1
      ? (sources.data ?? []).find((source) => source.id === syncDialogSources[0])?.name ?? t("sync.selectSources")
      : t("sync.selectedSources", { count: String(syncDialogSources.length) });
  const visibleRuns = useMemo(
    () => (runs.data ?? []).filter((run) => executionSource === "all" || run.source_id === executionSource),
    [runs.data, executionSource],
  );
  const executionColumns = useMemo<ColumnDef<SyncRun>[]>(() => [
    {
      id: "source",
      accessorFn: (run) => sources.data?.find((source) => source.id === run.source_id)?.name ?? t("sync.unknownSource"),
      header: t("sync.source"),
      cell: ({ row }) => {
        const source = sources.data?.find((item) => item.id === row.original.source_id);
        return <><strong>{source?.name ?? t("sync.unknownSource")}</strong><small>{source?.provider ?? row.original.source_id}</small></>;
      },
    },
    {
      accessorKey: "status",
      header: t("sync.status"),
      cell: ({ row }) => {
        const status = row.original.status;
        const Icon = status === "succeeded" ? CheckCircle2 : status === "failed" ? XCircle : LoaderCircle;
        const color = status === "succeeded"
          ? "border-emerald-500/25 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
          : status === "failed"
            ? "border-destructive/25 bg-destructive/10 text-destructive"
            : "border-sky-500/25 bg-sky-500/10 text-sky-700 dark:text-sky-300";
        return <Badge variant="outline" className={`gap-1.5 font-medium ${color}`} title={t("sync.attempt", { attempt: String(row.original.attempt_count), max: "3" })}><Icon className={`size-3.5 ${status === "running" ? "animate-spin" : ""}`} aria-hidden />{t(`sync.${status}` as const)}{row.original.attempt_count > 1 && <span>{row.original.attempt_count}/3</span>}</Badge>;
      },
    },
    {
      accessorKey: "fetched_count",
      header: t("sync.products"),
      cell: ({ row }) => <span className="grid gap-0.5">
        <strong>{row.original.fetched_count}</strong>
        {row.original.created_count !== null && row.original.updated_count !== null && row.original.unchanged_count !== null
          && <small>{t("sync.resultCounts", {
            created: String(row.original.created_count),
            updated: String(row.original.updated_count),
            unchanged: String(row.original.unchanged_count),
          })}</small>}
      </span>,
    },
    {
      id: "duration",
      accessorFn: (run) => run.finished_at ?? "",
      header: t("sync.duration"),
      cell: ({ row }) => formatSyncDuration(row.original.started_at, row.original.finished_at),
    },
    { accessorKey: "started_at", header: t("sync.started"), cell: ({ row }) => formatDate(row.original.started_at) },
    { accessorKey: "finished_at", header: t("sync.finished"), cell: ({ row }) => formatDate(row.original.finished_at) },
    {
      id: "action",
      enableSorting: false,
      header: () => <div className="w-full text-center">{t("users.actions")}</div>,
      cell: ({ row }) => {
        const source = sources.data?.find((item) => item.id === row.original.source_id);
        return <div className="flex items-center justify-center gap-1">
          <TooltipProvider delayDuration={150}><Tooltip><TooltipTrigger asChild><Button type="button" variant="ghost" size="icon" className="size-8" aria-label={t("sync.runAgain")} disabled={!source?.enabled || sync.isPending || !account.permissions.includes("catalog:sync")} onClick={() => source && sync.mutate(source.provider)}><Play className="size-4" /></Button></TooltipTrigger><TooltipContent>{t("sync.runAgain")}</TooltipContent></Tooltip></TooltipProvider>
          {row.original.error_code && <TooltipProvider delayDuration={150}><Tooltip><TooltipTrigger asChild><Button type="button" variant="ghost" size="icon" className="size-8" aria-label={t("sync.viewError")} onClick={() => setErrorRun(row.original)}><Eye className="size-4" /></Button></TooltipTrigger><TooltipContent>{t("sync.viewError")}</TooltipContent></Tooltip></TooltipProvider>}
        </div>;
      },
    },
  ], [account.permissions, sources.data, sync]);
  const executionsTable = useReactTable({
    data: visibleRuns,
    columns: executionColumns,
    state: { sorting: executionSorting },
    onSortingChange: setExecutionSorting,
    initialState: { pagination: { pageSize: 20 } },
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
  });
  const productColumns = useMemo<ColumnDef<Product>[]>(() => [
    {
      accessorKey: "title",
      header: t("products.product"),
      cell: ({ row }) => <><strong>{row.original.title}</strong><small>{row.original.brand ?? t("products.unbranded")}</small></>,
    },
    { accessorKey: "external_id", header: t("products.externalId"), cell: ({ row }) => <code className="bo-action-code">{row.original.external_id}</code> },
    { accessorKey: "category", header: t("products.category") },
    { accessorKey: "sku", header: t("products.sku"), cell: ({ row }) => row.original.sku ?? "—" },
    { accessorKey: "price_minor", header: t("products.price"), cell: ({ row }) => formatPrice(row.original.price_minor, row.original.currency) },
    { accessorKey: "stock", header: t("products.stock"), cell: ({ row }) => row.original.stock ?? t("products.unknownStock") },
    {
      id: "history",
      enableSorting: false,
      header: t("products.history"),
      cell: ({ row }) => <Button
        type="button"
        variant="ghost"
        size="icon"
        className="size-8"
        aria-label={t("products.viewHistory", { product: row.original.title })}
        title={t("products.viewHistory", { product: row.original.title })}
        onClick={() => setHistoryProduct(row.original)}
      ><History className="size-4" /></Button>,
    },
  ], []);
  const productsTable = useReactTable({
    data: products.data?.items ?? [],
    columns: productColumns,
    state: { sorting: productSorting, pagination: productPagination },
    onSortingChange: setProductSorting,
    onPaginationChange: (updater: Updater<PaginationState>) => setProductPagination(updater),
    manualPagination: true,
    rowCount: products.data?.total ?? 0,
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });
  useEffect(() => { setProductPagination((current) => ({ ...current, pageIndex: 0 })); }, [search]);
  useEffect(() => {
    const media = matchMedia("(prefers-color-scheme: dark)");
    const onChange = (event: MediaQueryListEvent) => setSystemTheme(event.matches ? "dark" : "light");
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, []);
  useEffect(() => {
    localStorage.setItem("supplier-admin-theme", theme);
    document.documentElement.dataset.theme = activeTheme;
    return () => { delete document.documentElement.dataset.theme; };
  }, [theme, activeTheme]);

  return (
    <div className="bo-shell admin-shell supplier-dashboard" data-theme={activeTheme} data-sidebar-collapsed={collapsed}>
      <aside className="bo-sidebar sticky top-0 h-dvh self-start">
        <div className="bo-sidebar-top"><Link className="bo-brand" to="/catalog"><span className="bo-brand-icon">S</span><span>SUPPLIER<span className="bo-brand-dot">.</span><small>CATALOG OPERATIONS</small></span></Link><SidebarToggle collapsed={collapsed} onToggle={toggleSidebar} controls="supplier-navigation" className="bo-sidebar-toggle" /></div>
        <nav id="supplier-navigation" className="bo-nav" aria-label={t("common.supplierSync")}>
          <section className="bo-nav-group"><h2>{t("common.general")}</h2>
            <Link className="bo-nav-item" data-tooltip={collapsed ? t("common.dashboard") : undefined} to="/admin/dashboard"><LayoutDashboard size={17} /><span>{t("common.dashboard")}</span></Link>
            <Link className={`bo-nav-item ${section === "suppliers" ? "is-active" : ""}`} data-tooltip={collapsed ? t("common.suppliers") : undefined} to="/catalog"><Store size={17} /><span>{t("common.suppliers")}</span></Link>
            <Link className={`bo-nav-item ${section === "executions" ? "is-active" : ""}`} data-tooltip={collapsed ? t("sync.nav") : undefined} to="/executions"><RefreshCw size={17} /><span>{t("sync.nav")}</span></Link>
            <Link className={`bo-nav-item ${section === "products" ? "is-active" : ""}`} data-tooltip={collapsed ? t("products.title") : undefined} to="/products"><Package size={17} /><span>{t("products.title")}</span></Link>
            <Link className={`bo-nav-item ${section === "alerts" ? "is-active" : ""}`} data-tooltip={collapsed ? t("alerts.nav") : undefined} to="/alerts"><Bell size={17} /><span>{t("alerts.nav")}</span></Link>
          </section>
          {account.permissions.includes("users:read") && <><section className="bo-nav-group"><h2>{t("common.security")}</h2><Link className="bo-nav-item" data-tooltip={collapsed ? t("users.nav") : undefined} to="/admin/users"><Users size={17} /><span>{t("users.nav")}</span></Link></section><section className="bo-nav-group"><h2>{t("common.other")}</h2><Link className="bo-nav-item" data-tooltip={collapsed ? t("common.settings") : undefined} to="/admin/settings"><Settings size={17} /><span>{t("common.settings")}</span></Link></section></>}
        </nav>
        <details className="bo-user-menu"><summary className="bo-sidebar-account" aria-label={t("common.accountMenu")} title={collapsed ? t("common.accountMenu") : undefined}><AccountAvatar userId={account.id} displayName={account.display_name} /><span className="bo-user-meta"><strong>{account.display_name}</strong><small>{account.email}</small></span><ChevronUp size={15} /></summary>
          <div className="bo-user-popover"><strong className="bo-user-popover-title">{account.display_name}</strong><small>{account.email}</small><button className="bo-logout" type="button" onClick={async () => { await authApi.signOut(); onLogout(); }}><LogOut size={15} />{t("common.signOut")}</button></div>
        </details>
      </aside>
      <div className="bo-main">
        <header className="bo-header"><div className="bo-breadcrumb"><span>Supplier Sync</span><span>/</span><strong>{t(section === "suppliers" ? "common.suppliers" : section === "products" ? "products.title" : section === "alerts" ? "alerts.title" : "sync.executions")}</strong></div><div className="bo-header-actions">
          <button type="button" className="bo-global-search-trigger" onClick={() => section === "products" ? searchInput.current?.focus() : onNavigate("/products")}><Search size={15} /><span>{t("products.search")}</span><kbd>⌘ F</kbd></button>
          <details className="bo-profile-menu bo-theme-menu"><summary className="bo-icon-button" aria-label={t("common.displayMode")} title={t("common.displayMode")}>{activeTheme === "light" ? <Sun size={17} /> : <Moon size={17} />}</summary><div className="bo-profile-popover bo-theme-popover"><strong>{t("common.displayMode")}</strong>{(["light", "dark", "system"] as const).map((value) => <button className="bo-profile-link" type="button" key={value} onClick={(event) => { setTheme(value); event.currentTarget.closest("details")?.removeAttribute("open"); }}>{t(`common.${value}` as const)}{theme === value && <Check size={15} />}</button>)}</div></details>
          <details className="bo-profile-menu"><summary aria-label={t("common.accountMenu")} title={t("common.accountMenu")}><AccountAvatar userId={account.id} displayName={account.display_name} /></summary><div className="bo-profile-popover"><div className="bo-profile-heading"><AccountAvatar userId={account.id} displayName={account.display_name} /><span><strong>{account.display_name}</strong><small>{account.email}</small></span></div><button type="button" className="bo-profile-link" onClick={(event) => { setPasswordOpen((open) => !open); event.currentTarget.closest("details")?.removeAttribute("open"); }}><Settings size={15} />{t("password.change")}</button><button type="button" className="bo-profile-link bo-logout" onClick={async () => { await authApi.signOut(); onLogout(); }}><LogOut size={15} />{t("common.signOut")}</button></div></details>
        </div></header>
        <main className="bo-page">
          <div className="bo-page-heading"><div><span>{section === "suppliers" ? t("sources.eyebrow") : section === "products" ? t("products.eyebrow") : section === "alerts" ? t("alerts.eyebrow") : t("sync.eyebrow")}</span><h1>{t(section === "suppliers" ? "common.suppliers" : section === "products" ? "products.title" : section === "alerts" ? "alerts.title" : "sync.executions")}</h1><p>{t(section === "suppliers" ? "sources.description" : section === "products" ? "products.description" : section === "alerts" ? "alerts.description" : "sync.description")}</p></div></div>
          {section === "suppliers" && <>
            <section className="bo-card">
              <header className="bo-card-header"><div><h2>{t("sources.titlePlural")}</h2><p>{t("sources.descriptionPlural")}</p></div><div className="flex items-center gap-2"><span className="bo-count-badge">{t("sources.count", { count: String(sources.data?.length ?? 0) })}</span>{account.permissions.includes("users:write") && <Button type="button" onClick={() => setSourceForm({ name: "", provider: SOURCE_PROVIDER_OPTIONS[0].value, enabled: true, sync_interval_minutes: 60, credential_username: "", credential_token: "", clear_token: false, has_token: false })}><Plus size={15} />{t("sources.add")}</Button>}</div></header>
            {sources.isPending ? <p className="bo-empty">{t("sources.loading")}</p> : sources.isError ? <p className="bo-form-error p-4">{t("sources.loadError")}</p> : <div className="supplier-source-grid">{sources.data.map((source) => <article className="grid h-full content-start gap-4 rounded-xl border border-zinc-200 bg-white p-4 text-zinc-950 shadow-sm transition-shadow hover:shadow-md dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100" key={source.id}>
              <div className="flex items-center justify-between gap-3">
                <span className="grid size-9 shrink-0 place-items-center rounded-md border border-zinc-200 bg-zinc-50 text-xs font-semibold text-zinc-600 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300">{SOURCE_PROVIDER_OPTIONS.find((provider) => provider.value === source.provider)!.abbreviation}</span>
                <Badge variant={source.enabled ? "success" : "muted"}>{t(source.enabled ? "sources.enabled" : "sources.disabled")}</Badge>
              </div>
              <div className="grid min-w-0 gap-1">
                <h3 className="break-words text-base font-semibold leading-5 tracking-tight text-zinc-900 dark:text-zinc-100">{source.name}</h3>
                <p className="flex flex-wrap items-center gap-1.5 text-xs leading-4 text-zinc-500 dark:text-zinc-400"><span>{t("sources.provider")}</span><code className="rounded border border-zinc-200 bg-zinc-50 px-1.5 py-0.5 font-mono text-[11px] text-zinc-600 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300">{source.provider}</code></p>
              </div>
              <div className="grid grid-cols-2 gap-2 rounded-md bg-zinc-50 p-3 dark:bg-zinc-800/70">
                <div className="grid min-w-0 content-start gap-1">
                  <span className="text-xs leading-4 text-zinc-500 dark:text-zinc-400">{t("sources.lastSync")}</span>
                  <strong className="break-words text-sm font-medium leading-5 text-zinc-800 dark:text-zinc-200">{formatDate(source.last_synced_at)}</strong>
                </div>
                <div className="grid min-w-0 content-start gap-1">
                  <span className="text-xs leading-4 text-zinc-500 dark:text-zinc-400">{t("sources.syncFrequency")}</span>
                  <strong className="break-words text-sm font-medium leading-5 text-zinc-800 dark:text-zinc-200">{source.sync_interval_minutes ? t("sources.frequencyHours", { hours: String(source.sync_interval_minutes / 60) }) : t("sources.manualOnly")}</strong>
                </div>
              </div>
              <div className="flex flex-wrap gap-2 border-t border-zinc-200 pt-3 dark:border-zinc-700">
                {account.permissions.includes("users:write") && <>
                  <Button type="button" variant="outline" className="h-9 text-[13px]" onClick={() => setSourceForm({ id: source.id, name: source.name, provider: source.provider, enabled: source.enabled, sync_interval_minutes: source.sync_interval_minutes, credential_username: source.credential_username ?? "", credential_token: "", clear_token: false, has_token: source.has_token })}><Pencil className="size-3.5" />{t("sources.edit")}</Button>
                  <Button type="button" variant="outline" className="h-9 text-[13px]" disabled={removeSource.isPending} title={t("sources.historyConflict")} onClick={() => { if (window.confirm(t("sources.deleteConfirm", { name: source.name }))) removeSource.mutate(source.id); }}><Trash2 className="size-3.5" />{t("sources.delete")}</Button>
                </>}
                <Button type="button" className="h-9 text-[13px]" disabled={!source.enabled || sync.isPending || !account.permissions.includes("catalog:sync")} onClick={() => sync.mutate(source.provider)}>{sync.isPending && sync.variables === source.provider ? t("sources.syncing") : t("sources.syncNow")}</Button>
              </div>
            </article>)}</div>}
            {sync.isError && <p className="bo-form-error p-4" role="alert">{t("sources.syncError")}</p>}
            {removeSource.isError && <p className="bo-form-error p-4" role="alert">{removeSource.error.message === "conflict" ? t("sources.historyConflict") : t("sources.deleteError")}</p>}
            {saveSource.isError && <p className="bo-form-error p-4" role="alert">{t("sources.saveError")}</p>}
          </section>
          {sourceForm && <div className="fixed inset-0 z-50 grid place-items-center bg-zinc-950/50 p-4" role="presentation" onMouseDown={(event) => {
            if (event.target === event.currentTarget) setSourceForm(null);
          }}>
            <Card className="max-h-[calc(100dvh-2rem)] w-full max-w-lg overflow-y-auto rounded-lg dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100" role="dialog" aria-modal="true" aria-labelledby="source-dialog-title">
              <form onSubmit={(event) => { event.preventDefault(); saveSource.mutate(); }}>
                <CardHeader className="gap-1 px-5 pb-3 pt-5">
                  <CardTitle id="source-dialog-title" className="text-lg font-semibold leading-6">{sourceForm.id ? t("sources.modalEdit") : t("sources.modalAdd")}</CardTitle>
                  <CardDescription className="text-sm leading-5 dark:text-zinc-400">{t("sources.adapterNote")}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-4 px-5 pb-5 pt-0">
                  <div className="grid gap-1.5"><Label className="text-sm font-medium leading-none text-zinc-700 dark:text-zinc-300" htmlFor="source-name">{t("sources.connectionName")}</Label><Input className="h-9 text-sm shadow-sm" id="source-name" required maxLength={100} value={sourceForm.name} onChange={(event) => setSourceForm({ ...sourceForm, name: event.target.value })} /></div>
                  {!sourceForm.id && <div className="grid gap-1.5">
                    <Label className="text-sm font-medium leading-none text-zinc-700 dark:text-zinc-300" htmlFor="source-provider">{t("sources.providerAdapter")}</Label>
                    <Select value={sourceForm.provider} onValueChange={(provider) => { if (isSupplierProvider(provider)) setSourceForm({ ...sourceForm, provider }); }}>
                      <SelectTrigger id="source-provider"><SelectValue /></SelectTrigger>
                      <SelectContent>{SOURCE_PROVIDER_OPTIONS.map((provider) => <SelectItem key={provider.value} value={provider.value}>{provider.label}</SelectItem>)}</SelectContent>
                    </Select>
                  </div>}
                  <div className="grid gap-2">
                    <div className="flex items-start gap-3 rounded-md border border-zinc-200 p-3 dark:border-zinc-700">
                      <input id="source-schedule-enabled" className="mt-0.5 size-4 shrink-0 accent-zinc-900 dark:accent-zinc-100" type="checkbox" checked={sourceForm.sync_interval_minutes !== null} onChange={(event) => setSourceForm({ ...sourceForm, sync_interval_minutes: event.target.checked ? 60 : null })} />
                      <Label className="grid gap-1 text-sm font-medium leading-5 text-zinc-900 dark:text-zinc-100" htmlFor="source-schedule-enabled"><span>{t("sources.automaticSync")}</span><small className="text-xs font-normal leading-4 text-zinc-500 dark:text-zinc-400">{t("sources.automaticSyncHelp")}</small></Label>
                    </div>
                    {sourceForm.sync_interval_minutes !== null && <>
                    <Label className="text-sm font-medium leading-none text-zinc-700 dark:text-zinc-300" htmlFor="source-sync-frequency">{t("sources.syncFrequency")}</Label>
                    <Select value={String(sourceForm.sync_interval_minutes)} onValueChange={(value) => setSourceForm({ ...sourceForm, sync_interval_minutes: Number(value) })}>
                      <SelectTrigger className="h-9 text-sm" id="source-sync-frequency"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="60">{t("sources.everyHour")}</SelectItem>
                        <SelectItem value="360">{t("sources.everySixHours")}</SelectItem>
                        <SelectItem value="720">{t("sources.everyTwelveHours")}</SelectItem>
                        <SelectItem value="1440">{t("sources.everyDay")}</SelectItem>
                      </SelectContent>
                    </Select>
                    <p className="text-xs leading-4 text-zinc-500 dark:text-zinc-400">{t("sources.frequencyHelp")}</p>
                    </>}
                  </div>
                  <div className="grid gap-3 rounded-md border border-zinc-200 p-3 dark:border-zinc-700">
                    <div className="grid gap-1"><h3 className="text-sm font-medium leading-5 text-zinc-900 dark:text-zinc-100">{t("sources.credentialsTitle")}</h3><p className="text-xs leading-4 text-zinc-500 dark:text-zinc-400">{t("sources.credentialsHelp")}</p></div>
                    <div className="grid gap-1.5"><Label className="text-sm font-medium leading-none text-zinc-700 dark:text-zinc-300" htmlFor="source-username">{t("sources.usernameOptional")}</Label><Input className="h-9 text-sm shadow-sm" id="source-username" autoComplete="username" value={sourceForm.credential_username} onChange={(event) => setSourceForm({ ...sourceForm, credential_username: event.target.value })} /></div>
                    <div className="grid gap-1.5"><Label className="text-sm font-medium leading-none text-zinc-700 dark:text-zinc-300" htmlFor="source-token">{t("sources.tokenOptional")}</Label><Input className="h-9 text-sm shadow-sm" id="source-token" type="password" autoComplete="new-password" value={sourceForm.credential_token} placeholder={sourceForm.has_token ? t("sources.tokenStored") : undefined} onChange={(event) => setSourceForm({ ...sourceForm, credential_token: event.target.value, clear_token: false })} />{sourceForm.has_token && <label className="flex items-center gap-2 text-xs leading-4 text-zinc-600 dark:text-zinc-300"><input className="size-4 accent-zinc-900 dark:accent-zinc-100" type="checkbox" checked={sourceForm.clear_token} onChange={(event) => setSourceForm({ ...sourceForm, clear_token: event.target.checked, credential_token: "" })} />{t("sources.removeStoredToken")}</label>}</div>
                  </div>
                  <div className="flex items-start gap-3 rounded-md border border-zinc-200 p-3 dark:border-zinc-700">
                    <input id="source-enabled" className="mt-0.5 size-4 shrink-0 accent-zinc-900 dark:accent-zinc-100" type="checkbox" checked={sourceForm.enabled} onChange={(event) => setSourceForm({ ...sourceForm, enabled: event.target.checked })} />
                    <Label className="grid gap-1 text-sm font-medium leading-5 text-zinc-900 dark:text-zinc-100" htmlFor="source-enabled"><span>{t("sources.enabledForSync")}</span><small className="text-xs font-normal leading-4 text-zinc-500 dark:text-zinc-400">{t("sources.enabledHelp")}</small></Label>
                  </div>
                  <div className="flex justify-end gap-2 border-t border-zinc-200 pt-3 dark:border-zinc-700">
                    <Button className="h-9 px-3 text-[13px] font-medium" type="button" variant="outline" onClick={() => setSourceForm(null)} disabled={saveSource.isPending}>{t("sources.cancel")}</Button>
                    <Button className="h-9 px-3 text-[13px] font-medium" type="submit" disabled={saveSource.isPending}>{saveSource.isPending ? t("sources.saving") : t("sources.save")}</Button>
                  </div>
                </CardContent>
              </form>
            </Card>
          </div>}
          </>}
          {section === "executions" && <section className="bo-card">
            <header className="bo-card-header bo-list-header !justify-end"><div className="flex items-center gap-2"><Select value={executionSource} onValueChange={setExecutionSource}><SelectTrigger className="!h-[34px] !w-[190px] !px-3 !text-xs !font-medium" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px" }} aria-label={t("sync.filter")}><SelectValue /></SelectTrigger><SelectContent><SelectItem value="all">{t("sync.allSources")}</SelectItem>{(sources.data ?? []).map((source) => <SelectItem key={source.id} value={source.id}>{source.name}</SelectItem>)}</SelectContent></Select>{account.permissions.includes("catalog:sync") && <Button type="button" size="sm" className="!h-[34px] !px-3 !text-xs !font-medium" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px", lineHeight: "16px" }} onClick={() => setSyncDialogOpen(true)} disabled={sync.isPending || !sources.data?.some((source) => source.enabled)}><Play className="size-4" />{t("sync.startSync")}</Button>}</div></header>
            {runs.isError && <p className="bo-form-error p-4" role="alert">{t("sync.loadError")}</p>}
            <DataTable table={executionsTable} emptyMessage={runs.isPending ? t("sync.loading") : visibleRuns.length === 0 && runs.data?.length ? t("sync.emptySource") : t("sync.empty")} />
          </section>}
          {section === "products" && <section className="bo-card">
            <header className="bo-card-header bo-list-header !justify-end"><label className="bo-search"><Search size={15} /><input ref={searchInput} value={search} onChange={(event) => { setProductPagination((current) => ({ ...current, pageIndex: 0 })); setSearch(event.target.value); }} placeholder={t("products.search")} /></label></header>
            {products.isError && <p className="bo-form-error p-4" role="alert">{t("products.loadError")}</p>}
            <DataTable table={productsTable} emptyMessage={products.isPending ? t("products.loading") : search ? t("products.noMatch") : t("products.empty")} />
          </section>}
          {section === "alerts" && <section className="bo-card">
            <header className="bo-card-header flex flex-wrap items-center justify-between gap-3">
              <div><h2 className="text-base font-semibold">{t("alerts.feedTitle")}</h2><p className="text-xs text-muted-foreground">{t("alerts.thresholdHelp")}</p></div>
              <div className="flex items-center gap-2">
                <Label htmlFor="alert-price-threshold" className="text-sm">{t("alerts.priceThreshold")}</Label>
                <Select value={String(alertThreshold)} onValueChange={(value) => setAlertThreshold(Number(value))}>
                  <SelectTrigger id="alert-price-threshold" className="h-9 w-24 text-sm"><SelectValue /></SelectTrigger>
                  <SelectContent>
                    {[5, 10, 20, 50].map((threshold) => <SelectItem key={threshold} value={String(threshold)}>{threshold}%</SelectItem>)}
                  </SelectContent>
                </Select>
              </div>
            </header>
            {productAlerts.isError && <p className="bo-form-error p-4" role="alert">{t("alerts.loadError")}</p>}
            {productAlerts.isPending
              ? <p className="bo-empty">{t("alerts.loading")}</p>
              : productAlerts.data?.length
                ? <ul className="grid gap-3 p-4">
                  {productAlerts.data.map((alert: ProductAlert) => {
                    const priceChangePercent = alert.previous_price_minor && alert.previous_price_minor > 0
                      ? Math.abs((alert.price_minor - alert.previous_price_minor) / alert.previous_price_minor * 100)
                      : null;
                    const Icon = alert.kind === "price_increase"
                      ? ArrowUpRight
                      : alert.kind === "price_decrease"
                        ? ArrowDownRight
                        : alert.kind === "out_of_stock"
                          ? PackageX
                          : PackageCheck;
                    const tone = alert.kind === "price_increase" || alert.kind === "out_of_stock"
                      ? "border-amber-500/25 bg-amber-500/10 text-amber-700 dark:text-amber-300"
                      : "border-emerald-500/25 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300";
                    return <li key={`${alert.change_id}:${alert.kind}`} className="grid gap-3 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center">
                      <div className="grid min-w-0 gap-2">
                        <div className="flex flex-wrap items-center gap-2">
                          <Badge variant="outline" className={`gap-1.5 ${tone}`}><Icon className="size-3.5" aria-hidden />{t(`alerts.${alert.kind}` as const)}</Badge>
                          <span className="text-xs text-muted-foreground">{alert.source_name} · {alert.external_id}</span>
                        </div>
                        <strong className="break-words text-sm font-medium">{alert.product_title}</strong>
                        {(alert.kind === "price_increase" || alert.kind === "price_decrease") && alert.previous_price_minor !== null
                          ? <span className="text-sm text-muted-foreground">
                            {formatPrice(alert.previous_price_minor, alert.previous_currency ?? alert.currency)} → {formatPrice(alert.price_minor, alert.currency)}
                            {priceChangePercent !== null && <span className="ml-1.5">({priceChangePercent.toFixed(1)}%)</span>}
                          </span>
                          : <span className="text-sm text-muted-foreground">{t("alerts.stockChange", {
                            previous: formatStock(alert.previous_stock),
                            current: formatStock(alert.stock),
                          })}</span>}
                      </div>
                      <time className="text-xs text-muted-foreground">{formatDate(alert.changed_at)}</time>
                    </li>;
                  })}
                </ul>
                : <div className="bo-empty grid justify-items-center gap-2 py-12"><Bell className="size-8 opacity-40" /><p>{t("alerts.empty")}</p><Link className="text-sm underline underline-offset-4" to="/products">{t("alerts.viewProducts")}</Link></div>}
          </section>}
          {passwordOpen && <PasswordSettings onChanged={onLogout} onClose={() => setPasswordOpen(false)} />}
          {section === "products" && <p className="supplier-footnote">{t("products.footnote")}</p>}
        </main>
      </div>
      <Dialog open={errorRun !== null} onOpenChange={(open) => { if (!open) setErrorRun(null); }}>
        {errorRun && <DialogContent>
          <DialogHeader>
            <DialogTitle>{t("sync.errorTitle")}</DialogTitle>
            <DialogDescription>{t("sync.errorDescription")}</DialogDescription>
          </DialogHeader>
          <div className="rounded-md border border-rose-200 bg-rose-50 p-3 font-mono text-sm text-rose-800 dark:border-rose-900 dark:bg-rose-950/40 dark:text-rose-200">{errorRun.error_code}</div>
        </DialogContent>}
      </Dialog>
      <Dialog open={historyProduct !== null} onOpenChange={(open) => { if (!open) setHistoryProduct(null); }}>
        {historyProduct && <DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("products.historyTitle")}</DialogTitle>
            <DialogDescription>{historyProduct.title}</DialogDescription>
          </DialogHeader>
          {productHistory.isPending
            ? <p className="py-6 text-sm text-muted-foreground">{t("products.historyLoading")}</p>
            : productHistory.isError
              ? <p className="py-6 text-sm text-destructive" role="alert">{t("products.historyError")}</p>
              : productHistory.data.length === 0
                ? <p className="py-6 text-sm text-muted-foreground">{t("products.historyEmpty")}</p>
                : <ol className="grid gap-3">
                  {productHistory.data.map((change) => <li key={change.id} className="grid gap-3 rounded-lg border p-4 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center">
                    <div className="grid gap-1">
                      <strong className="text-sm font-medium">{change.is_initial
                        ? t("products.historyBaseline")
                        : t("products.historyChanged")}</strong>
                      <span className="text-xs text-muted-foreground">
                        {t("products.historyPrice")}: {change.is_initial || change.previous_price_minor === null
                          ? formatPrice(change.price_minor, change.currency)
                          : `${formatPrice(change.previous_price_minor, change.previous_currency ?? change.currency)} → ${formatPrice(change.price_minor, change.currency)}`}
                      </span>
                      <span className="text-xs text-muted-foreground">
                        {t("products.historyStock")}: {change.is_initial || change.previous_price_minor === null && change.previous_stock === null
                          ? formatStock(change.stock)
                          : `${formatStock(change.previous_stock)} → ${formatStock(change.stock)}`}
                      </span>
                    </div>
                    <time className="text-xs text-muted-foreground">{formatDate(change.changed_at)}</time>
                  </li>)}
                </ol>}
        </DialogContent>}
      </Dialog>
      <Dialog open={syncDialogOpen} onOpenChange={setSyncDialogOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle className="!text-base !font-semibold" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "16px", lineHeight: "24px" }}>{t("sync.startSync")}</DialogTitle>
            <DialogDescription className="!text-xs" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px", lineHeight: "18px" }}>{t("sync.selectSourcesDescription")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <Label className="!text-xs !font-medium text-zinc-700 dark:text-zinc-300" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px" }}>{t("sync.source")}</Label>
            <div className="grid gap-1">
              <Button type="button" variant="outline" className="h-9 w-full justify-between !text-xs !font-normal" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px", lineHeight: "16px" }} aria-label={t("sync.selectSources")} aria-expanded={syncSourcesListOpen} aria-haspopup="listbox" onClick={() => setSyncSourcesListOpen((open) => !open)}>
                <span className="truncate">{syncDialogSelectionLabel}</span><ChevronDown className={`size-4 shrink-0 opacity-50 transition-transform ${syncSourcesListOpen ? "rotate-180" : ""}`} />
              </Button>
              {syncSourcesListOpen && <div role="listbox" aria-label={t("sync.selectSources")} aria-multiselectable="true" className="max-h-40 overflow-y-auto rounded-md border border-zinc-200 bg-white p-1 shadow-sm dark:border-zinc-700 dark:bg-zinc-900">
                {[{ id: "all", name: t("sync.allSources") }, ...(sources.data ?? []).filter((source) => source.enabled).map((source) => ({ id: source.id, name: source.name }))].map((source) => {
                  const selected = syncDialogSources.includes("all") ? source.id === "all" : syncDialogSources.includes(source.id);
                  return <button key={source.id} type="button" role="option" aria-selected={selected} className="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left !text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px", lineHeight: "18px" }} onClick={() => toggleSyncDialogSource(source.id)}>
                    <span className={`grid size-4 shrink-0 place-items-center rounded-[4px] border ${selected ? "border-zinc-900 bg-zinc-900 text-white dark:border-zinc-100 dark:bg-zinc-100 dark:text-zinc-900" : "border-zinc-300 dark:border-zinc-600"}`}>{selected && <Check className="size-3" />}</span>
                    {source.name}
                  </button>;
                })}
              </div>}
            </div>
          </div>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="outline" className="!text-xs" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px", lineHeight: "16px" }} onClick={() => setSyncDialogOpen(false)} disabled={sync.isPending}>{t("sources.cancel")}</Button>
            <Button type="button" className="!text-xs" style={{ fontFamily: "Manrope, system-ui, sans-serif", fontSize: "12px", lineHeight: "16px" }} onClick={() => void startSelectedSyncs()} disabled={sync.isPending || syncDialogSources.length === 0}>{sync.isPending ? t("sources.syncing") : t("sync.confirmSync")}</Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function PasswordSettings({ onChanged, onClose }: { onChanged: () => void; onClose: () => void }) {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [error, setError] = useState("");
  const mutation = useMutation({
    mutationFn: () => authApi.changePassword(current, next),
    onSuccess: async () => {
      setCurrent("");
      setNext("");
      onClose();
      await authApi.signOut();
      onChanged();
    },
    onError: () => setError(t("password.failed")),
  });
  return (
    <section className="bo-card password-settings">
      <header className="bo-card-header"><div><h2>{t("password.change")}</h2><p>{t("password.setNew")}</p></div><button type="button" className="bo-row-action" onClick={onClose}>{t("password.close")}</button></header>
      <form className="password-form" onSubmit={(event) => { event.preventDefault(); setError(""); mutation.mutate(); }}>
        <label>{t("password.current")}<input type="password" autoComplete="current-password" required value={current} onChange={(event) => setCurrent(event.target.value)} /></label>
        <label>{t("password.new")}<input type="password" autoComplete="new-password" minLength={12} required value={next} onChange={(event) => setNext(event.target.value)} /></label>
        <button className="sync-button" type="submit" disabled={mutation.isPending}>{mutation.isPending ? t("password.saving") : t("password.update")}</button>
        {error && <p className="error" role="alert">{error}</p>}
      </form>
    </section>
  );
}
