import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getCoreRowModel, getPaginationRowModel, getSortedRowModel, useReactTable, type ColumnDef, type SortingState } from "@tanstack/react-table";
import { Check, CircleCheck, CircleX, Copy, KeyRound, Plus, Search, ShieldOff } from "lucide-react";
import { Badge } from "./badge";
import { DataTable } from "./data-table";
import { getLanguage, t } from "./i18n";
import { Button } from "./components/ui/button";
import { apiClientsApi, type CreatedApiClient } from "./services/api-clients-api";
import type { ApiClient } from "./domain/models";

function date(value: string | null, spanish: boolean) {
  return value
    ? new Intl.DateTimeFormat(spanish ? "es-ES" : "en-US", { dateStyle: "medium", timeStyle: "short" }).format(new Date(value))
    : t("common.never");
}

export function ApiClientsPanel() {
  const language = getLanguage();
  const spanish = language === "es";
  const text = useMemo(() => ({
    create: t("api.create"),
    name: t("api.integrationName"), clientId: t("api.clientId"), permissions: t("api.permissions"), status: t("api.status"), lastUsed: t("api.lastUsed"), actions: t("api.actions"),
    active: t("api.active"), revoked: t("api.revoked"), revoke: t("api.revoke"), loadError: t("api.loadError"),
    loading: t("api.loading"), empty: t("api.empty"), created: t("api.created"), createTitle: t("api.create"),
    search: t("api.search"), noMatch: t("api.noMatch"),
    createDescription: t("api.createDescription"), all: t("api.selectAll"),
    catalogRead: t("api.catalogRead"), scopesError: t("api.scopesError"),
    cancel: t("users.cancel"), creating: t("api.creating"), createButton: t("api.createButton"),
    createdTitle: t("api.createdTitle"), secretWarning: t("api.secretWarning"),
    secret: t("api.secret"), saved: t("api.savedSecret"), copyClient: t("api.copyClient"), copySecret: t("api.copySecret"),
    copyError: t("api.copyError"), requestError: t("api.requestError"),
  }), [language]);
  const client = useQueryClient();
  const clients = useQuery({ queryKey: ["api-clients"], queryFn: apiClientsApi.list });
  const scopes = useQuery({ queryKey: ["api-client-scopes"], queryFn: apiClientsApi.scopes });
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [search, setSearch] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const [created, setCreated] = useState<CreatedApiClient | null>(null);
  const [error, setError] = useState("");
  const [sorting, setSorting] = useState<SortingState>([]);
  const availableScopes = scopes.data ?? [];
  const allSelected = availableScopes.length > 0 && selected.length === availableScopes.length;
  const create = useMutation({
    mutationFn: () => apiClientsApi.create(name, selected),
    onSuccess: async (value) => { setCreated(value); setCreating(false); setName(""); setSelected([]); await client.invalidateQueries({ queryKey: ["api-clients"] }); },
    onError: (cause: Error) => setError(cause.message),
  });
  const revoke = useMutation({
    mutationFn: (id: string) => apiClientsApi.revoke(id),
    onSuccess: () => client.invalidateQueries({ queryKey: ["api-clients"] }),
    onError: (cause: Error) => setError(cause.message),
  });
  const copy = async (value: string) => {
    try { await navigator.clipboard.writeText(value); }
    catch { setError(text.copyError); }
  };
  const scopeLabel = (scope: string) => scope === "catalog:read" ? text.catalogRead : scope;
  const rows = useMemo(() => (clients.data ?? []).filter((item) =>
    `${item.name} ${item.client_id} ${item.scopes.join(" ")}`.toLowerCase().includes(search.toLowerCase()),
  ), [clients.data, search]);
  const columns = useMemo<ColumnDef<ApiClient>[]>(() => [
    {
      accessorKey: "name",
      header: text.name,
      cell: ({ row }) => <span className="grid gap-1"><strong>{row.original.name}</strong><small className="text-xs text-zinc-500">{text.created} {date(row.original.created_at, spanish)}</small></span>,
    },
    {
      accessorKey: "client_id",
      header: text.clientId,
      cell: ({ row }) => <span className="flex min-w-0 items-center gap-1"><code className="min-w-0 break-all text-xs">{row.original.client_id}</code><Button type="button" variant="ghost" size="icon" className="size-8 shrink-0" aria-label={text.copyClient} onClick={() => void copy(row.original.client_id)}><Copy /></Button></span>,
    },
    {
      id: "scopes",
      accessorFn: (item) => item.scopes.join(", "),
      header: text.permissions,
      enableSorting: false,
      cell: ({ row }) => <div className="flex flex-wrap gap-1">{row.original.scopes.map((scope) => <Badge variant="secondary" key={scope}><KeyRound size={11} /> {scopeLabel(scope)}</Badge>)}</div>,
    },
    {
      accessorKey: "active",
      header: text.status,
      cell: ({ row }) => <Badge variant={row.original.active ? "success" : "muted"}>{row.original.active ? <CircleCheck size={12} /> : <CircleX size={12} />}{row.original.active ? text.active : text.revoked}</Badge>,
    },
    {
      id: "last_used_at",
      accessorFn: (item) => item.last_used_at ?? "",
      header: text.lastUsed,
      cell: ({ row }) => date(row.original.last_used_at, spanish),
    },
    {
      id: "actions",
      enableSorting: false,
      header: text.actions,
      cell: ({ row }) => <Button type="button" variant="ghost" size="sm" disabled={!row.original.active || revoke.isPending} onClick={() => revoke.mutate(row.original.id)}>{row.original.active ? <><ShieldOff />{text.revoke}</> : text.revoked}</Button>,
    },
  ], [revoke.isPending, spanish, text]);
  const table = useReactTable({
    data: rows,
    columns,
    state: { sorting },
    onSortingChange: setSorting,
    initialState: { pagination: { pageSize: 20 } },
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
  });

  return <section className="bo-card">
     <header className="bo-card-header bo-list-header !justify-end"><div className="flex flex-wrap items-center gap-2"><label className="bo-search"><Search size={15} /><input type="search" aria-label={text.search} value={search} onChange={(event) => setSearch(event.target.value)} placeholder={text.search} /></label><Button type="button" onClick={() => { setError(""); setCreating(true); }}><Plus size={16} />{text.create}</Button></div></header>
    {error && <p className="bo-form-error p-4" role="alert">{error === "invalid_input" ? t("api.invalidInput") : error === "unauthenticated" ? t("api.sessionExpired") : error === "conflict" ? t("api.conflict") : error}</p>}
    {clients.isError ? <p className="bo-form-error p-4" role="alert">{text.loadError}</p> : <div className="bo-table-wrap"><DataTable table={table} tableClassName="min-w-[760px]" emptyMessage={clients.isPending ? text.loading : rows.length === 0 && clients.data?.length ? text.noMatch : text.empty} /></div>}
    {creating && <div className="fixed inset-0 z-50 grid place-items-center bg-zinc-950/50 p-4" role="presentation" onMouseDown={(event) => {
      if (event.target === event.currentTarget) setCreating(false);
    }}>
      <section className="grid w-full max-w-lg gap-5 rounded-xl border border-zinc-200 bg-white p-6 text-zinc-900 shadow-2xl dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100" role="dialog" aria-modal="true" aria-labelledby="create-client-title">
        <header><h2 id="create-client-title" className="text-lg font-semibold">{text.createTitle}</h2><p className="mt-1 text-sm text-zinc-500 dark:text-zinc-400">{text.createDescription}</p></header>
        <label className="grid gap-2 text-sm font-medium">{text.name}<input className="h-9 w-full rounded-md border border-zinc-200 bg-transparent px-3 text-sm font-normal shadow-sm outline-none focus-visible:ring-2 focus-visible:ring-zinc-400 dark:border-zinc-700 dark:focus-visible:ring-zinc-500" autoFocus maxLength={100} value={name} onChange={(event) => setName(event.target.value)} /></label>
        <fieldset className="grid max-h-64 gap-3 overflow-y-auto rounded-md border border-zinc-200 p-3 dark:border-zinc-700">
          <legend className="px-1 text-sm font-medium">{text.permissions}</legend>
          <label className="flex items-center gap-2 border-b border-zinc-200 pb-3 text-sm font-medium dark:border-zinc-700"><input className="size-4 accent-zinc-900 dark:accent-zinc-100" type="checkbox" checked={allSelected} disabled={!availableScopes.length} onChange={(event) => setSelected(event.target.checked ? availableScopes : [])} />{text.all}</label>
          <div className="grid gap-2 sm:grid-cols-2">{availableScopes.map((scope) => <label className="flex items-center gap-2 text-sm text-zinc-700 dark:text-zinc-300" key={scope}><input className="size-4 accent-zinc-900 dark:accent-zinc-100" type="checkbox" checked={selected.includes(scope)} onChange={(event) => setSelected((value) => event.target.checked ? [...value, scope] : value.filter((item) => item !== scope))} />{scopeLabel(scope)}</label>)}</div>
          {scopes.isError && <p className="text-sm text-rose-700 dark:text-rose-300" role="alert">{text.scopesError}</p>}
        </fieldset>
        {create.isError && <p className="text-sm text-rose-700 dark:text-rose-300" role="alert">{error || text.requestError}</p>}
        <div className="flex justify-end gap-2 border-t border-zinc-200 pt-3 dark:border-zinc-700">
          <Button type="button" variant="outline" onClick={() => setCreating(false)} disabled={create.isPending}>{text.cancel}</Button>
          <Button type="button" disabled={create.isPending || !name.trim() || !selected.length} onClick={() => create.mutate()}><Plus />{create.isPending ? text.creating : text.createButton}</Button>
        </div>
      </section>
    </div>}
    {created && <div className="fixed inset-0 z-50 grid place-items-center bg-zinc-950/50 p-4" role="presentation">
      <section className="grid w-full max-w-md gap-5 rounded-xl border border-zinc-200 bg-white p-6 text-zinc-900 shadow-2xl dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100" role="dialog" aria-modal="true" aria-labelledby="client-created-title">
        <header><h2 id="client-created-title" className="flex items-center gap-2 text-lg font-semibold"><Check className="text-emerald-600" />{text.createdTitle}</h2><p className="mt-1 text-sm text-zinc-500 dark:text-zinc-400">{text.secretWarning}</p></header>
        <label className="grid gap-2 text-sm font-medium">{text.clientId}<span className="flex items-center gap-2 rounded-md border border-zinc-200 bg-zinc-50 p-2 dark:border-zinc-700 dark:bg-zinc-800"><code className="min-w-0 flex-1 break-all text-xs">{created.client.client_id}</code><Button type="button" variant="ghost" size="icon" className="size-8 shrink-0" onClick={() => void copy(created.client.client_id)} aria-label={text.copyClient}><Copy /></Button></span></label>
        <label className="grid gap-2 text-sm font-medium">{text.secret}<span className="flex items-center gap-2 rounded-md border border-zinc-200 bg-zinc-50 p-2 dark:border-zinc-700 dark:bg-zinc-800"><code className="min-w-0 flex-1 break-all text-xs">{created.secret}</code><Button type="button" variant="ghost" size="icon" className="size-8 shrink-0" onClick={() => void copy(created.secret)} aria-label={text.copySecret}><Copy /></Button></span></label>
        <div className="flex justify-end border-t border-zinc-200 pt-3 dark:border-zinc-700"><Button type="button" onClick={() => setCreated(null)}>{text.saved}</Button></div>
      </section>
    </div>}
  </section>;
}
