import { useEffect, useMemo, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getCoreRowModel, getPaginationRowModel, getSortedRowModel, useReactTable, type ColumnDef, type SortingState } from "@tanstack/react-table";
import { BadgeCheck, Bell, Camera, Check, ChevronUp, CircleMinus, CircleUserRound, EllipsisVertical, Languages, LayoutDashboard, LogOut, Monitor, Moon, Package, Palette, Pencil, Plus, RefreshCw, Search, Settings, ShieldCheck, Store, Sun, Trash2, UserRound, Users } from "lucide-react";
import { toast } from "sonner";
import { SyncDashboardWidgets } from "./dashboard-widgets";
import { ApiClientsPanel } from "./api-clients";
import { Badge } from "./badge";
import { t } from "./i18n";
import { AccountAvatar } from "./account-avatar";
import { DataTable } from "./data-table";
import { Button } from "./components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "./components/ui/card";
import { Input } from "./components/ui/input";
import { Label } from "./components/ui/label";
import { SidebarToggle, usePersistentSidebar } from "./components/sidebar-controls";
import { authApi } from "./services/auth-api";
import { adminApi } from "./services/admin-api";
import { catalogApi } from "./services/catalog-api";
import type { AccessPermission, AccessRole, Account } from "./domain/models";
import { GlobalAdminSearch, type AdminDestination } from "./features/admin/global-admin-search";

type AdminPage = AdminDestination;

export function AdminPanel({ account, page, createUserRoute, userId, userMode, onLogout, onNavigate, onNavigateCreate, onNavigateUser, onCatalog, onProducts, onExecutions }: { account: Account; page: AdminPage; createUserRoute: boolean; userId: string | null; userMode: "view" | "edit" | null; onLogout: () => void; onNavigate: (page: AdminPage) => void; onNavigateCreate: () => void; onNavigateUser: (id: string, mode: "view" | "edit") => void; onCatalog: () => void; onProducts: () => void; onExecutions: () => void }) {
  const { collapsed, toggle: toggleSidebar } = usePersistentSidebar("supplier-admin-sidebar-collapsed");
  const [theme, setTheme] = useState<"light" | "dark" | "system">(() => {
    const saved = localStorage.getItem("supplier-admin-theme");
    return saved === "dark" || saved === "system" ? saved : "light";
  });
  const [systemTheme, setSystemTheme] = useState<"light" | "dark">(() => matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
  const activeTheme = theme === "system" ? systemTheme : theme;
  const [searchOpen, setSearchOpen] = useState(false);
  const [globalSearch, setGlobalSearch] = useState("");
  const globalSearchInput = useRef<HTMLInputElement>(null);
  const avatarInput = useRef<HTMLInputElement>(null);
  const [avatarUrl, setAvatarUrl] = useState("");
  const [avatarSaving, setAvatarSaving] = useState(false);
  const [settingsSection, setSettingsSection] = useState<"profile" | "access" | "appearance" | "notifications" | "display">("profile");
  const [currentPassword, setCurrentPassword] = useState("");
  const [nextPassword, setNextPassword] = useState("");
  const [passwordError, setPasswordError] = useState("");
  const [userStatus, setUserStatus] = useState<"all" | "active" | "inactive">("all");
  const [usersTab, setUsersTab] = useState<"users" | "api-clients">("users");
  const [usersSorting, setUsersSorting] = useState<SortingState>([]);
  const [rolesSorting, setRolesSorting] = useState<SortingState>([]);
  const [permissionsSorting, setPermissionsSorting] = useState<SortingState>([]);
  const [search, setSearch] = useState("");
  const [rolesSearch, setRolesSearch] = useState("");
  const [permissionsSearch, setPermissionsSearch] = useState("");
  const [newName, setNewName] = useState("");
  const [newEmail, setNewEmail] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [editing, setEditing] = useState<Account | null>(null);
  const [selectedRole, setSelectedRole] = useState<AccessRole | null>(null);
  const [roleName, setRoleName] = useState("");
  const [roleDescription, setRoleDescription] = useState("");
  const [rolePermissions, setRolePermissions] = useState<string[]>([]);
  const [roleFormOpen, setRoleFormOpen] = useState(false);
  const [rolesForUser, setRolesForUser] = useState<string | null>(null);
  const [activityForUser, setActivityForUser] = useState<string | null>(null);
  const [selectedRoleIds, setSelectedRoleIds] = useState<string[]>([]);
  const [error, setError] = useState("");
  const queryClient = useQueryClient();
  const users = useQuery({ queryKey: ["admin-users"], queryFn: adminApi.listUsers });
  const supplierRuns = useQuery({
    queryKey: ["admin-dashboard-sync-runs"],
    queryFn: () => catalogApi.listRuns(),
    enabled: page === "dashboard" && account.permissions.includes("catalog:read"),
  });
  const supplierSources = useQuery({
    queryKey: ["admin-dashboard-sync-sources"],
    queryFn: () => catalogApi.listSources(),
    enabled: page === "dashboard" && account.permissions.includes("catalog:read"),
  });
  const routeUser = users.data?.find((user) => user.id === userId) ?? null;
  useEffect(() => {
    if (userMode === "edit" && routeUser) setEditing(routeUser);
    if (!userId) setEditing(null);
  }, [routeUser, userId, userMode]);
  const roles = useQuery({ queryKey: ["admin-roles"], queryFn: adminApi.listRoles, enabled: page === "roles" || page === "dashboard" || page === "settings" || rolesForUser !== null });
  const permissions = useQuery({ queryKey: ["admin-permissions"], queryFn: adminApi.listPermissions, enabled: page === "roles" || page === "permissions" || page === "dashboard" || page === "settings" });
  const canManageRoles = account.permissions.includes("roles:write");
  const userRoles = useQuery({ queryKey: ["admin-user-roles", rolesForUser], queryFn: () => adminApi.userRoles(rolesForUser!), enabled: rolesForUser !== null });
  useEffect(() => setSelectedRoleIds(userRoles.data?.map((role) => role.name) ?? []), [userRoles.data]);
  const activity = useQuery({ queryKey: ["admin-user-activity", activityForUser], queryFn: () => adminApi.userActivity(activityForUser!), enabled: activityForUser !== null });
  const passwordMutation = useMutation({
    mutationFn: () => authApi.changePassword(currentPassword, nextPassword),
    onSuccess: async () => { await authApi.signOut(); onLogout(); },
    onError: (cause: Error) => setPasswordError(cause.message),
  });
  const refreshUsers = () => queryClient.invalidateQueries({ queryKey: ["admin-users"] });
  const createUser = useMutation({
    mutationFn: () => adminApi.createUser({ email: newEmail, display_name: newName, password: newPassword }),
    onSuccess: async () => { setNewName(""); setNewEmail(""); setNewPassword(""); setError(""); await refreshUsers(); toast.success(t("users.createSuccess")); onNavigate("users"); },
    onError: (cause) => setError(cause.message),
  });
  const updateUser = useMutation({
    mutationFn: () => adminApi.updateUser(editing!.id, { display_name: editing!.display_name, email: editing!.email }),
    onSuccess: async () => { const updatedId = editing!.id; setEditing(null); setError(""); await refreshUsers(); onNavigateUser(updatedId, "view"); },
    onError: (cause) => setError(cause.message),
  });
  const toggleActive = useMutation({
    mutationFn: (user: Account) => adminApi.setUserActive(user.id, !user.active),
    onSuccess: refreshUsers,
    onError: (cause) => setError(cause.message),
  });
  const assignRoles = useMutation({
    mutationFn: () => adminApi.assignUserRoles(rolesForUser!, roles.data?.filter((role) => selectedRoleIds.includes(role.name)).map((role) => role.id) ?? []),
    onSuccess: async () => { await Promise.all([queryClient.invalidateQueries({ queryKey: ["admin-user-roles", rolesForUser] }), refreshUsers()]); setError(""); },
    onError: (cause) => setError(cause.message),
  });
  const saveRole = useMutation({
    mutationFn: () => adminApi.saveRole(selectedRole?.id ?? null, selectedRole
      ? { description: roleDescription, permissions: rolePermissions }
      : { name: roleName, description: roleDescription, permissions: rolePermissions }),
    onSuccess: async () => { setSelectedRole(null); setRoleName(""); setRoleDescription(""); setRoleFormOpen(false); await Promise.all([queryClient.invalidateQueries({ queryKey: ["admin-roles"] }), refreshUsers()]); setError(""); },
    onError: (cause) => setError(cause.message),
  });
  const removeRole = useMutation({
    mutationFn: (id: string) => adminApi.deleteRole(id),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["admin-roles"] }),
    onError: (cause) => setError(cause.message),
  });
  const filteredUsers = useMemo(() => (users.data ?? []).filter((user) =>
    (userStatus === "all" || user.active === (userStatus === "active")) &&
    `${user.display_name} ${user.email} ${user.roles.join(" ")}`.toLowerCase().includes(search.toLowerCase())),
  [users.data, userStatus, search]);
  const userColumns = useMemo<ColumnDef<Account>[]>(() => [
    {
      id: "user",
      accessorFn: (user) => `${user.display_name} ${user.email}`,
      header: t("users.user"),
      cell: ({ row }) => <div className="bo-user-cell"><UserAvatar user={row.original} /><span><strong>{row.original.display_name}</strong><small>{row.original.email}</small></span></div>,
    },
    {
      id: "role",
      accessorFn: (user) => user.roles.join(", ") || user.role,
      header: t("users.role"),
      cell: ({ row }) => <Badge variant="outline"><ShieldCheck size={12} aria-hidden="true" />{row.original.roles.join(", ") || (row.original.role === "admin" ? t("users.administrator") : t("users.regularUser"))}</Badge>,
    },
    {
      accessorKey: "active",
      header: t("users.status"),
      cell: ({ row }) => <Badge variant="outline" className={`gap-1.5 font-medium ${row.original.active ? "border-emerald-500/25 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300" : "border-border bg-muted text-muted-foreground"}`}>{row.original.active ? <BadgeCheck className="size-3.5" aria-hidden /> : <CircleMinus className="size-3.5" aria-hidden />}{t(row.original.active ? "users.activeStatus" : "users.inactiveStatus")}</Badge>,
    },
    {
      accessorKey: "created_at",
      header: t("users.joined"),
      cell: ({ row }) => new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(new Date(row.original.created_at)),
    },
    {
      id: "actions",
      enableSorting: false,
      header: () => <span className="sr-only">{t("users.actions")}</span>,
      cell: ({ row }) => {
        const user = row.original;
        return <details className="relative">
          <summary className="grid size-8 list-none place-items-center rounded-md text-zinc-500 hover:bg-zinc-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-zinc-400 dark:text-zinc-400 dark:hover:bg-zinc-800" aria-label={`${t("users.actions")}: ${user.display_name}`}><EllipsisVertical size={16} /></summary>
          <div className="absolute right-0 top-full z-20 mt-1 grid min-w-32 rounded-md border border-zinc-200 bg-white p-1 text-sm shadow-lg dark:border-zinc-700 dark:bg-zinc-900">
            <button className="rounded px-2 py-1.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-800" type="button" onClick={() => onNavigateUser(user.id, "view")}>{t("users.view")}</button>
            {account.permissions.includes("users:write") && <button className="rounded px-2 py-1.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-800" type="button" onClick={() => onNavigateUser(user.id, "edit")}>{t("users.edit")}</button>}
            {account.permissions.includes("users:write") && <button className="rounded px-2 py-1.5 text-left hover:bg-zinc-100 disabled:opacity-50 dark:hover:bg-zinc-800" type="button" disabled={toggleActive.isPending || (user.id === account.id && user.active)} onClick={() => toggleActive.mutate(user)}>{t(user.active ? "users.deactivate" : "users.activate")}</button>}
          </div>
        </details>;
      },
    },
  ], [account.id, account.permissions, onNavigateUser, toggleActive.mutate, toggleActive.isPending]);
  const usersTable = useReactTable({
    data: filteredUsers,
    columns: userColumns,
    state: { sorting: usersSorting },
    onSortingChange: setUsersSorting,
    initialState: { pagination: { pageSize: 20 } },
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
  });
  const filteredRoles = useMemo(() => (roles.data ?? []).filter((role) =>
    `${role.name} ${role.description} ${role.permissions.join(" ")}`.toLowerCase().includes(rolesSearch.toLowerCase()),
  ), [roles.data, rolesSearch]);
  const filteredPermissions = useMemo(() => (permissions.data ?? []).filter((permission) =>
    `${permission.name} ${permission.description} ${permission.group_name}`.toLowerCase().includes(permissionsSearch.toLowerCase()),
  ), [permissions.data, permissionsSearch]);
  const roleColumns = useMemo<ColumnDef<AccessRole>[]>(() => [
    {
      accessorKey: "name",
      header: t("users.role"),
      cell: ({ row }) => <div className="grid gap-1">
        <strong>{row.original.name}</strong>
        <small className="text-zinc-500 dark:text-zinc-400">{row.original.description || t("admin.noDescription")}</small>
        {row.original.system && <small className="text-emerald-700 dark:text-emerald-400">{t("users.system")}</small>}
      </div>,
    },
    {
      id: "permissions",
      accessorFn: (role) => role.permissions.join(", "),
      header: t("users.permissions"),
      enableSorting: false,
      cell: ({ row }) => <div className="flex flex-wrap gap-1">{row.original.permissions.length
        ? row.original.permissions.map((permission) => <Badge key={permission} variant="secondary">{permission}</Badge>)
        : <span className="text-zinc-500">—</span>}</div>,
    },
    { accessorKey: "user_count", header: t("users.title"), cell: ({ row }) => row.original.user_count },
    {
      id: "actions",
      enableSorting: false,
      header: () => <span className="sr-only">{t("users.actions")}</span>,
      cell: ({ row }) => <div className="flex justify-end gap-1">
        {canManageRoles && !row.original.system && <>
          <Button type="button" variant="ghost" size="icon" className="size-8" aria-label={`${t("users.edit")} ${row.original.name}`} onClick={() => startRole(row.original)}><Pencil /></Button>
          <Button type="button" variant="ghost" size="icon" className="size-8" aria-label={`${t("admin.delete")} ${row.original.name}`} title={row.original.user_count > 0 ? t("admin.roleInUse") : t("admin.delete")} onClick={() => {
            if (row.original.user_count === 0 && window.confirm(t("admin.confirmDeleteRole", { name: row.original.name }))) removeRole.mutate(row.original.id);
          }} disabled={row.original.user_count > 0 || removeRole.isPending}><Trash2 /></Button>
        </>}
      </div>,
    },
  ], [canManageRoles, removeRole.isPending, removeRole.mutate, startRole]);
  const rolesTable = useReactTable({
    data: filteredRoles,
    columns: roleColumns,
    state: { sorting: rolesSorting },
    onSortingChange: setRolesSorting,
    initialState: { pagination: { pageSize: 20 } },
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
  });
  const permissionColumns = useMemo<ColumnDef<AccessPermission>[]>(() => [
    {
      accessorKey: "description",
      header: t("users.permissions"),
      cell: ({ row }) => <div className="grid gap-1"><strong>{row.original.description}</strong><code className="text-xs text-zinc-500 dark:text-zinc-400">{row.original.name}</code></div>,
    },
    {
      accessorKey: "group_name",
      header: t("admin.permissionGroup"),
      cell: ({ row }) => <Badge variant="outline">{row.original.group_name === "users" ? t("access.users") : row.original.group_name === "roles" ? t("access.roles") : row.original.group_name}</Badge>,
    },
  ], []);
  const permissionsTable = useReactTable({
    data: filteredPermissions,
    columns: permissionColumns,
    state: { sorting: permissionsSorting },
    onSortingChange: setPermissionsSorting,
    initialState: { pagination: { pageSize: 20 } },
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
  });
  useEffect(() => { usersTable.setPageIndex(0); }, [search, userStatus, usersTable]);
  const activeUsers = (users.data ?? []).filter((user) => user.active).length;
  const searchText = globalSearch.trim().toLowerCase();
  const searchPages = useMemo(() => [
    { page: "dashboard" as const, label: t("common.dashboard"), description: t("admin.dashboard") },
    { page: "users" as const, label: t("users.nav"), description: t("users.description") },
    { page: "roles" as const, label: t("access.roles"), description: t("admin.roleDescription") },
    { page: "permissions" as const, label: t("access.permissions"), description: t("admin.permissionDescription") },
    { page: "settings" as const, label: t("common.settings"), description: t("admin.settingsDescription") },
  ].filter((item) => `${item.label} ${item.description}`.toLowerCase().includes(searchText)), [searchText]);
  const searchUsers = (users.data ?? []).filter((user) => `${user.display_name} ${user.email}`.toLowerCase().includes(searchText));
  useEffect(() => {
    localStorage.setItem("supplier-admin-theme", theme);
    document.documentElement.dataset.theme = activeTheme;
    return () => { delete document.documentElement.dataset.theme; };
  }, [activeTheme, theme]);
  useEffect(() => {
    const media = matchMedia("(prefers-color-scheme: dark)");
    const update = (event: MediaQueryListEvent) => setSystemTheme(event.matches ? "dark" : "light");
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);
  useEffect(() => {
    const onShortcut = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setSearchOpen(true);
      }
    };
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, []);
  useEffect(() => {
    if (searchOpen) requestAnimationFrame(() => globalSearchInput.current?.focus());
  }, [searchOpen]);
  useEffect(() => {
    let objectUrl = "";
    let cancelled = false;
    void fetch("/api/v1/auth/avatar", { credentials: "same-origin" }).then(async (response) => {
      if (!response.ok) return null;
      return response.blob();
    }).then((blob) => {
      if (cancelled || !blob) return;
      objectUrl = URL.createObjectURL(blob);
      setAvatarUrl(objectUrl);
    }).catch(() => undefined);
    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [account.id]);
  async function uploadAvatar(file?: File) {
    if (!file) return;
    if (!["image/png", "image/jpeg", "image/webp"].includes(file.type)) {
      toast.error(t("admin.invalidImageType"));
      return;
    }
    if (file.size > 1024 * 1024) {
      toast.error(t("admin.imageTooLarge"));
      return;
    }
    setAvatarSaving(true);
    try {
      const response = await fetch("/api/v1/auth/avatar", { method: "POST", credentials: "same-origin", headers: { "Content-Type": file.type }, body: file });
      if (!response.ok) {
        const body = await response.json().catch(() => ({})) as { error?: string };
        throw new Error(body.error ?? "internal_error");
      }
      const oldUrl = avatarUrl;
      const newUrl = URL.createObjectURL(file);
      setAvatarUrl(newUrl);
      if (oldUrl) URL.revokeObjectURL(oldUrl);
      toast.success(t("admin.imageSaved"));
    } catch (cause) {
      const message = cause instanceof Error && cause.message === "invalid_input"
        ? t("admin.imageValidationError")
        : cause instanceof Error && cause.message === "unauthenticated"
          ? t("admin.sessionExpired")
          : cause instanceof Error && cause.message === "internal_error"
            ? t("admin.imageSaveMigrationError")
            : t("admin.imageSaveError");
      toast.error(message);
    } finally {
      setAvatarSaving(false);
    }
  }

  function startRole(role?: AccessRole) {
    setRoleFormOpen(true);
    setSelectedRole(role ?? null);
    setRoleName(role?.name ?? "");
    setRoleDescription(role?.description ?? "");
    setRolePermissions(role?.permissions ?? []);
    setError("");
  }

  async function endSession() {
    await fetch("/api/v1/auth/logout", { method: "POST" });
    onLogout();
  }

  const pageTitle = page === "users" ? t("users.title") : page === "roles" ? t("access.roles") : page === "permissions" ? t("access.permissions") : page === "api-clients" ? t("users.apiClients") : page === "settings" ? t("common.settings") : t("common.dashboard");
  return (
    <div className="bo-shell admin-shell" data-theme={activeTheme} data-sidebar-collapsed={collapsed}>
      <aside className="bo-sidebar sticky top-0 h-dvh self-start">
        <div className="bo-sidebar-top">
          <a className="bo-brand" href="/admin/dashboard" onClick={(event) => { event.preventDefault(); onNavigate("dashboard"); }}><span className="bo-brand-icon">S</span><span>SUPPLIER<span className="bo-brand-dot">.</span><small>SUPPLIER SYNC ADMIN</small></span></a>
          <SidebarToggle collapsed={collapsed} onToggle={toggleSidebar} controls="supplier-admin-navigation" className="bo-sidebar-toggle" />
        </div>
        <nav id="supplier-admin-navigation" className="bo-nav" aria-label={t("common.administration")}>
          <section className="bo-nav-group"><h2>{t("common.general")}</h2>
            <button type="button" className={`bo-nav-item ${page === "dashboard" ? "is-active" : ""}`} aria-current={page === "dashboard" ? "page" : undefined} data-tooltip={collapsed ? t("common.dashboard") : undefined} onClick={() => onNavigate("dashboard")}><LayoutDashboard size={17} /><span>{t("common.dashboard")}</span></button>
            <button type="button" className="bo-nav-item" data-tooltip={collapsed ? t("common.suppliers") : undefined} onClick={onCatalog}><Store size={17} /><span>{t("common.suppliers")}</span></button>
            <button type="button" className="bo-nav-item" data-tooltip={collapsed ? t("sync.nav") : undefined} onClick={onExecutions}><RefreshCw size={17} /><span>{t("sync.nav")}</span></button>
            <button type="button" className="bo-nav-item" data-tooltip={collapsed ? t("products.title") : undefined} onClick={onProducts}><Package size={17} /><span>{t("products.title")}</span></button>
          </section>
          <section className="bo-nav-group"><h2>{t("common.security")}</h2><button type="button" className={`bo-nav-item ${["users", "api-clients", "roles", "permissions"].includes(page) ? "is-active" : ""}`} aria-current={["users", "api-clients", "roles", "permissions"].includes(page) ? "page" : undefined} data-tooltip={collapsed ? t("users.nav") : undefined} onClick={() => { setError(""); onNavigate("users"); }}><Users size={17} /><span>{t("users.nav")}</span></button></section>
          <section className="bo-nav-group"><h2>{t("common.other")}</h2><button type="button" className={`bo-nav-item ${page === "settings" ? "is-active" : ""}`} aria-current={page === "settings" ? "page" : undefined} data-tooltip={collapsed ? t("common.settings") : undefined} onClick={() => onNavigate("settings")}><Settings size={17} /><span>{t("common.settings")}</span></button></section>
        </nav>
        <details className="bo-user-menu">
          <summary className="bo-sidebar-account" aria-label={t("common.accountMenu")} title={collapsed ? t("common.accountMenu") : undefined}><AccountAvatar userId={account.id} displayName={account.display_name} src={avatarUrl} /><span className="bo-user-meta"><strong>{account.display_name}</strong><small>{account.email}</small></span><ChevronUp size={15} /></summary>
          <div className="bo-user-popover"><strong className="bo-user-popover-title">{account.display_name}</strong><small>{account.email}</small><button className="bo-logout" type="button" onClick={(event) => { onNavigate("settings"); event.currentTarget.closest("details")?.removeAttribute("open"); }}><Settings size={15} />{t("common.settings")}</button><button className="bo-logout" type="button" onClick={() => void endSession()}><LogOut size={15} />{t("common.signOut")}</button></div>
        </details>
      </aside>
      <div className="bo-main">
        <header className="bo-header"><div className="bo-breadcrumb"><span>{t("common.administration")}</span><span>/</span><strong>{pageTitle}</strong></div><div className="bo-header-actions">
          <button type="button" className="bo-global-search-trigger" onClick={() => setSearchOpen(true)}><Search size={15} /><span>{t("common.searchAdmin")}</span><kbd>⌘ K</kbd></button>
          <details className="bo-profile-menu bo-theme-menu"><summary className="bo-icon-button" aria-label={t("common.displayMode")} title={t("common.displayMode")}>{activeTheme === "light" ? <Sun size={17} /> : <Moon size={17} />}</summary><div className="bo-profile-popover bo-theme-popover"><strong>{t("common.displayMode")}</strong>{(["light", "dark", "system"] as const).map((value) => <button className="bo-profile-link" type="button" key={value} onClick={(event) => { setTheme(value); event.currentTarget.closest("details")?.removeAttribute("open"); }}>{t(`common.${value}` as const)}{theme === value && <Check size={15} />}</button>)}</div></details>
          <details className="bo-profile-menu"><summary aria-label={t("common.accountMenu")} title={t("common.accountMenu")}><AccountAvatar userId={account.id} displayName={account.display_name} src={avatarUrl} /></summary><div className="bo-profile-popover"><div className="bo-profile-heading"><AccountAvatar userId={account.id} displayName={account.display_name} src={avatarUrl} /><span><strong>{account.display_name}</strong><small>{account.email}</small></span></div><button type="button" className="bo-profile-link" onClick={(event) => { onNavigate("settings"); event.currentTarget.closest("details")?.removeAttribute("open"); }}><UserRound size={15} />{t("admin.profile")} &amp; {t("common.settings")}</button><button type="button" className="bo-profile-link bo-logout" onClick={() => void endSession()}><LogOut size={15} />{t("common.signOut")}</button></div></details>
        </div></header>
        <main className="bo-page !max-w-[1280px]">
    <section className="admin-section">
      {page === "dashboard" && <><div className="bo-page-heading"><div><span>SUPPLIER SYNC / {t("common.administration").toUpperCase()}</span><h1>{t("common.dashboard")}</h1><p>{t("admin.dashboard")}</p></div></div>
        {account.permissions.includes("catalog:read")
          ? <SyncDashboardWidgets runs={supplierRuns.data} sources={supplierSources.data} isPending={supplierRuns.isPending || supplierSources.isPending} isError={supplierRuns.isError || supplierSources.isError} />
          : <section><h2 className="sync-summary-title">{t("admin.access")}</h2><div className="bo-stats-grid"><article className="bo-metric"><div className="bo-metric-top">{t("users.registeredAccounts")}</div><strong>{users.data?.length ?? "—"}</strong><small>{t("users.allAccounts")}</small></article><article className="bo-metric"><div className="bo-metric-top">{t("admin.accessRoles")}</div><strong>{roles.data?.length ?? "—"}</strong><small>{t("admin.builtInRoles")}</small></article><article className="bo-metric"><div className="bo-metric-top">{t("users.permissions")}</div><strong>{permissions.data?.length ?? "—"}</strong><small>{t("admin.permissionDirectoryDescription")}</small></article></div></section>}
         </>}
      {page === "users" && !createUserRoute && userMode !== "edit" && <div className="bo-page-heading"><div><span>{t("users.eyebrow")}</span><h1>{userMode === "view" && routeUser ? routeUser.display_name : t("users.title")}</h1><p>{userMode ? t("users.description") : t("users.description")}</p></div>{userMode === "view" && routeUser ? <Button type="button" onClick={() => onNavigateUser(routeUser.id, "edit")}>{t("users.edit")}</Button> : !userMode ? <Button type="button" onClick={onNavigateCreate}><Plus size={15} />{t("users.create")}</Button> : null}</div>}
      {["roles", "permissions"].includes(page) && <div className="bo-tabs bo-access-control-tabs" role="tablist" aria-label={t("admin.accessControlSections")}>
        {(["users", "roles", "permissions"] as const).map((item) => <button key={item} type="button" role="tab" aria-selected={page === item} className={page === item ? "is-active" : ""} onClick={() => { setError(""); onNavigate(item); }}>{t(`access.${item}` as const)}</button>)}
      </div>}
      {page === "roles" && <div className="bo-page-heading"><div><span>{t("users.accessEyebrow")}</span><h1>{t("access.roles")}</h1><p>{t("admin.roleDescription")}</p></div>{canManageRoles && <Button type="button" onClick={() => startRole()}><Plus size={16} />{t("admin.createRole")}</Button>}</div>}
      {page === "permissions" && <div className="bo-page-heading"><div><span>{t("users.accessEyebrow")}</span><h1>{t("access.permissions")}</h1><p>{t("admin.permissionDescription")}</p></div></div>}
      {page === "users" && !createUserRoute && !userMode && <div className="bo-tabs bo-access-control-tabs" role="tablist" aria-label={t("admin.accessControlSections")}>
        {(["users", "roles", "permissions"] as const).map((item) => <button key={item} type="button" role="tab" aria-selected={page === item} className={page === item ? "is-active" : ""} onClick={() => { setError(""); onNavigate(item); }}>{t(`access.${item}` as const)}</button>)}
      </div>}
      {page === "api-clients" && <><div className="bo-page-heading"><div><span>{t("users.eyebrow")}</span><h1>{t("users.apiClients")}</h1><p>{t("api.description")}</p></div></div><div className="bo-tabs"><button type="button" onClick={() => onNavigate("users")}>{t("access.users")}</button><button type="button" className="is-active">{t("users.apiClients")}</button></div><ApiClientsPanel /></>}
      {error && !createUserRoute && <p className="error" role="alert">{error}</p>}

      {page === "users" && <>
        {createUserRoute && <section className="mx-auto grid w-full max-w-[1070px] gap-7">
          <header className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <p className="text-xs font-semibold uppercase tracking-wide text-emerald-700 dark:text-emerald-400">{t("users.accessEyebrow")}</p>
              <h1 className="mt-1 text-[30px] font-semibold leading-9 tracking-tight text-zinc-900 dark:text-zinc-100">{t("users.createTitle")}</h1>
              <p className="mt-2 text-lg text-zinc-500 dark:text-zinc-400">{t("users.passwordRequirement")}</p>
            </div>
            <Button type="button" variant="outline" className="h-12 px-6 text-base font-normal" onClick={() => onNavigate("users")} disabled={createUser.isPending}>{t("users.backShort")}</Button>
          </header>
          <Card className="rounded-2xl shadow-sm dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100">
            <form onSubmit={(event) => { event.preventDefault(); setError(""); createUser.mutate(); }}>
              <CardContent className="grid gap-x-7 gap-y-6 p-8 sm:grid-cols-2">
                <div className="grid content-start gap-2.5">
                  <Label className="text-base font-normal text-zinc-700 dark:text-zinc-300" htmlFor="new-user-name">{t("users.formName")}</Label>
                  <Input className="h-12 text-base" id="new-user-name" required maxLength={120} autoComplete="name" value={newName} onChange={(event) => setNewName(event.target.value)} />
                </div>
                <div className="grid content-start gap-2.5">
                  <Label className="text-base font-normal text-zinc-700 dark:text-zinc-300" htmlFor="new-user-email">{t("users.email")}</Label>
                  <Input className="h-12 text-base" id="new-user-email" required type="email" autoComplete="email" value={newEmail} onChange={(event) => setNewEmail(event.target.value)} />
                </div>
                <div className="grid content-start gap-2.5 sm:col-span-2">
                  <Label className="text-base font-normal text-zinc-700 dark:text-zinc-300" htmlFor="new-user-password">{t("users.formPassword")}</Label>
                  <Input className="h-12 text-base" id="new-user-password" required minLength={12} type="password" autoComplete="new-password" value={newPassword} onChange={(event) => setNewPassword(event.target.value)} />
                </div>
                {error && <div className="rounded-md border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-rose-900 dark:bg-rose-950/40 dark:text-rose-300 sm:col-span-2" role="alert">{error}</div>}
                <div className="flex justify-end gap-2 border-t border-zinc-200 pt-5 dark:border-zinc-700 sm:col-span-2">
                  <Button type="button" variant="outline" className="h-12 px-6 text-base font-normal" onClick={() => onNavigate("users")} disabled={createUser.isPending}>{t("users.cancel")}</Button>
                  <Button type="submit" className="h-12 px-6 text-base font-normal" disabled={createUser.isPending}><Check />{createUser.isPending ? t("users.creating") : t("users.createAccount")}</Button>
                </div>
              </CardContent>
            </form>
          </Card>
        </section>}
        {userMode === "view" && userId && !routeUser && <p className="bo-empty" role={users.isPending ? undefined : "alert"}>{users.isPending ? t("users.loadingUser") : t("users.userNotFound")}</p>}
        {userMode === "view" && routeUser && <section className="bo-card">
          <header className="bo-card-header"><div><h2>{t("users.accountProfile")}</h2><p>{routeUser.email}</p></div><button className="bo-row-action" type="button" onClick={() => onNavigate("users")}>{t("users.back")}</button></header>
          <div className="bo-account-details"><div><small>{t("users.status")}</small><Badge variant="outline" className={`gap-1.5 font-medium ${routeUser.active ? "border-emerald-500/25 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300" : "border-border bg-muted text-muted-foreground"}`}>{routeUser.active ? <BadgeCheck className="size-3.5" aria-hidden /> : <CircleMinus className="size-3.5" aria-hidden />}{t(routeUser.active ? "users.active" : "users.inactive")}</Badge></div><div><small>{t("users.role")}</small><strong>{routeUser.roles.join(", ") || (routeUser.role === "admin" ? t("users.administrator") : t("users.regularUser"))}</strong></div><div><small>{t("users.created")}</small><strong>{new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(new Date(routeUser.created_at))}</strong></div><div><small>{t("users.permissions")}</small><div className="flex flex-wrap gap-1">{routeUser.permissions.map((permission) => <Badge key={permission} variant="secondary">{permission}</Badge>)}</div></div></div>
          <div className="bo-tabs"><button type="button" className={activityForUser === routeUser.id ? "" : "is-active"} onClick={() => { setActivityForUser(null); setRolesForUser(null); }}>{t("users.profile")}</button><button type="button" className={rolesForUser === routeUser.id ? "is-active" : ""} onClick={() => { setRolesForUser(routeUser.id); setActivityForUser(null); }}>{t("users.assignedRoles")}</button><button type="button" className={activityForUser === routeUser.id ? "is-active" : ""} onClick={() => { setActivityForUser(routeUser.id); setRolesForUser(null); }}>{t("users.activity")}</button></div>
        </section>}
        {userMode === "edit" && <section className="mx-auto grid w-full max-w-[1070px] gap-7">
          {!routeUser
            ? <p role={users.isPending ? undefined : "alert"} className="bo-form-error">{users.isPending ? t("users.loadingUser") : t("users.userNotFound")}</p>
            : <>
              <header className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <p className="text-xs font-semibold uppercase tracking-wide text-emerald-700 dark:text-emerald-400">{t("users.accessEyebrow")}</p>
                  <h1 className="mt-1 text-[30px] font-semibold leading-9 tracking-tight text-zinc-900 dark:text-zinc-100">{t("users.editTitle")}</h1>
                  <p className="mt-2 text-lg text-zinc-500 dark:text-zinc-400">{t("users.editDescription")}</p>
                </div>
                <Button type="button" variant="outline" className="h-12 px-6 text-base font-normal" onClick={() => onNavigate("users")} disabled={updateUser.isPending}>{t("users.backShort")}</Button>
              </header>
              <Card className="rounded-2xl shadow-sm dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100">
                <form onSubmit={(event) => { event.preventDefault(); setError(""); updateUser.mutate(); }}>
                  <CardContent className="grid gap-x-7 gap-y-6 p-8 sm:grid-cols-2">
                    <div className="grid content-start gap-2.5">
                      <Label className="text-base font-normal text-zinc-700 dark:text-zinc-300" htmlFor="edit-user-name">{t("users.formName")}</Label>
                      <Input className="h-12 text-base" id="edit-user-name" required maxLength={120} value={editing?.display_name ?? routeUser.display_name} onChange={(event) => setEditing({ ...routeUser, ...editing, display_name: event.target.value })} />
                    </div>
                    <div className="grid content-start gap-2.5">
                      <Label className="text-base font-normal text-zinc-700 dark:text-zinc-300" htmlFor="edit-user-email">{t("users.email")}</Label>
                      <Input className="h-12 text-base" id="edit-user-email" required type="email" value={editing?.email ?? routeUser.email} onChange={(event) => setEditing({ ...routeUser, ...editing, email: event.target.value })} />
                    </div>
                    {error && <p className="text-sm text-rose-700 dark:text-rose-300 sm:col-span-2" role="alert">{error}</p>}
                    <div className="flex justify-end gap-2 border-t border-zinc-200 pt-5 dark:border-zinc-700 sm:col-span-2">
                      <Button type="button" variant="outline" className="h-12 px-6 text-base font-normal" onClick={() => onNavigateUser(routeUser.id, "view")} disabled={updateUser.isPending}>{t("users.cancel")}</Button>
                      <Button type="submit" className="h-12 px-6 text-base font-normal" disabled={updateUser.isPending}><Check />{updateUser.isPending ? t("users.saving") : t("users.save")}</Button>
                    </div>
                  </CardContent>
                </form>
              </Card>
            </>}
        </section>}
        {userId && rolesForUser === userId && <section className="bo-card"><header className="bo-card-header"><div><h2>{t("users.assignRoles")}</h2><p>{t("users.selectRoles")}</p></div></header><div className="bo-role-assignment">{(roles.data ?? []).map((role) => <label className="permission-check" key={role.id}><input type="checkbox" checked={selectedRoleIds.includes(role.name)} onChange={() => setSelectedRoleIds((current) => current.includes(role.name) ? current.filter((name) => name !== role.name) : [...current, role.name])} /><span><strong>{role.name}</strong><small>{role.description}</small></span></label>)}<Button type="button" disabled={!userRoles.data || assignRoles.isPending} onClick={() => assignRoles.mutate()}>{assignRoles.isPending ? t("users.saving") : t("users.saveAssignment")}</Button></div></section>}
        {userId && activityForUser === userId && <section className="bo-card"><header className="bo-card-header"><div><h2>{t("users.userActivity")}</h2><p>{t("users.recentActivity")}</p></div></header><div className="bo-activity-list">{activity.data?.items.map((event) => <div className="activity-row" key={event.id}><strong>{event.event_type.replaceAll("_", " ")}</strong><span>{event.actor_display_name ?? event.actor_email ?? t("users.system")}</span><time>{new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(new Date(event.created_at))}</time></div>)}{activity.isPending && <p className="bo-empty">{t("users.loading")}</p>}{activity.data?.items.length === 0 && <p className="bo-empty">{t("users.noActivity")}</p>}</div></section>}
        {!userId && !createUserRoute && <>
        <div className="bo-stats-grid">
          <UsersAdminMetric title={t("users.registeredAccounts")} value={users.data?.length ?? "—"} detail={t("users.allAccounts")} icon={Users} color="#168166" />
          <UsersAdminMetric title={t("users.activeUsers")} value={users.data ? activeUsers : "—"} detail={t("users.accessEnabled")} icon={CircleUserRound} color="#168166" />
          <UsersAdminMetric title={t("users.inactiveUsers")} value={users.data ? users.data.length - activeUsers : "—"} detail={t("users.accessDisabled")} icon={ShieldCheck} color="#e11d48" />
        </div>
        <div className="bo-tabs" role="tablist" aria-label={t("users.userAndApiTabs")}>
          <button type="button" role="tab" aria-selected={usersTab === "users"} className={usersTab === "users" ? "is-active" : ""} onClick={() => setUsersTab("users")}>{t("access.users")}</button>
          <button type="button" role="tab" aria-selected={usersTab === "api-clients"} className={usersTab === "api-clients" ? "is-active" : ""} onClick={() => setUsersTab("api-clients")}>{t("users.apiClients")}</button>
        </div>
        {usersTab === "api-clients" ? <ApiClientsPanel /> : <section className="bo-card">
        <header className="bo-card-header bo-list-header"><div><h2>{t("users.accounts")}</h2><p>{t("users.manageAccounts")}</p></div><label className="bo-search"><Search size={15} /><input type="search" aria-label={t("users.search")} value={search} onChange={(event) => setSearch(event.target.value)} placeholder={t("users.search")} /></label></header>
        <div className="bo-tabs" role="tablist" aria-label={t("users.filterStatus")}>{(["all", "active", "inactive"] as const).map((status) => <button key={status} type="button" className={userStatus === status ? "is-active" : ""} onClick={() => setUserStatus(status)}>{t(`users.${status}` as const)} <span>{status === "all" ? users.data?.length ?? 0 : (users.data ?? []).filter((user) => user.active === (status === "active")).length}</span></button>)}</div>
        <DataTable table={usersTable} emptyMessage={users.isPending ? t("users.loading") : t("users.empty")} tableClassName="bo-users-table" />
        </section>}
        </>}
      </>}

      {page === "roles" && <>
        <section className="bo-card mt-4">
          <header className="bo-card-header bo-list-header !justify-end"><label className="bo-search !ml-auto !w-full !max-w-[300px]"><Search size={15} /><input type="search" aria-label={t("admin.searchRoles")} placeholder={t("admin.searchRoles")} value={rolesSearch} onChange={(event) => setRolesSearch(event.target.value)} /></label></header>
          <DataTable table={rolesTable} emptyMessage={roles.isPending ? t("users.loading") : roles.data?.length ? t("admin.noRolesMatch") : t("users.empty")} />
        </section>
        {roleFormOpen && <Card className="dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100">
          <form onSubmit={(event) => { event.preventDefault(); setError(""); saveRole.mutate(); }}>
            <CardHeader>
              <CardTitle>{selectedRole ? `${t("admin.editRole")}: ${selectedRole.name}` : t("admin.newRole")}</CardTitle>
              <CardDescription className="dark:text-zinc-400">{t("admin.roleDescription")}</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-5">
              {!selectedRole && <div className="grid gap-2"><Label className="text-zinc-700 dark:text-zinc-300" htmlFor="access-role-name">{t("admin.roleName")}</Label><Input id="access-role-name" required maxLength={60} pattern="[A-Za-z0-9_-]+" value={roleName} onChange={(event) => setRoleName(event.target.value)} /></div>}
              <div className="grid gap-2"><Label className="text-zinc-700 dark:text-zinc-300" htmlFor="access-role-description">{t("admin.description")}</Label><Input id="access-role-description" maxLength={250} value={roleDescription} onChange={(event) => setRoleDescription(event.target.value)} /></div>
              <fieldset className="grid max-h-80 gap-1 overflow-y-auto rounded-md border border-zinc-200 p-4 dark:border-zinc-700">
                <legend className="px-1 text-sm font-medium">{t("users.permissions")}</legend>
                {(permissions.data ?? []).map((permission) => <label className="flex items-start gap-3 border-b border-zinc-100 py-2.5 text-sm last:border-0 dark:border-zinc-800" key={permission.name}>
                  <input className="mt-0.5 size-4 accent-zinc-900 dark:accent-zinc-100" type="checkbox" checked={rolePermissions.includes(permission.name)} onChange={(event) => setRolePermissions((current) => event.target.checked ? [...current, permission.name] : current.filter((value) => value !== permission.name))} />
                  <span className="grid gap-1"><strong className="font-medium">{permission.description}</strong><small className="text-xs text-zinc-500 dark:text-zinc-400">{permission.name}</small></span>
                </label>)}
              </fieldset>
              <div className="flex justify-end gap-2 border-t border-zinc-200 pt-4 dark:border-zinc-700">
                <Button type="button" variant="outline" onClick={() => { setRoleFormOpen(false); setSelectedRole(null); }} disabled={saveRole.isPending}>{t("admin.cancel")}</Button>
                <Button type="submit" disabled={saveRole.isPending}><Check />{saveRole.isPending ? t("admin.saving") : t("admin.saveRole")}</Button>
              </div>
            </CardContent>
          </form>
        </Card>}
      </>}

      {page === "permissions" && <>
        <section className="bo-card mt-4">
          <header className="bo-card-header bo-list-header !justify-end"><label className="bo-search !ml-auto !w-full !max-w-[300px]"><Search size={15} /><input type="search" aria-label={t("admin.searchPermissions")} placeholder={t("admin.searchPermissions")} value={permissionsSearch} onChange={(event) => setPermissionsSearch(event.target.value)} /></label></header>
          <DataTable table={permissionsTable} emptyMessage={permissions.isPending ? t("users.loading") : permissions.data?.length ? t("admin.noPermissionsMatch") : t("users.empty")} />
        </section>
      </>}
      {page === "settings" && <>
        <div className="bo-settings-heading"><h1>{t("common.settings")}</h1><p>{t("admin.settingsDescription")}</p></div>
        <hr className="bo-settings-divider" />
        <div className="bo-settings-layout">
          <nav className="bo-settings-nav" aria-label={t("common.settings")}>
            {([
              ["profile", t("admin.profile"), UserRound],
              ["access", t("admin.access"), ShieldCheck],
              ["appearance", t("admin.appearance"), Palette],
              ["notifications", t("admin.notifications"), Bell],
              ["display", t("admin.display"), Monitor],
            ] as const).map(([section, label, Icon]) => <button key={section} type="button" className={settingsSection === section ? "is-active" : ""} aria-current={settingsSection === section ? "page" : undefined} onClick={() => setSettingsSection(section)}><Icon size={18} />{label}</button>)}
          </nav>
          <section className="bo-settings-panel">
            <header><h2>{t(`admin.${settingsSection}` as const)}</h2><p>{t(`admin.${settingsSection}Description` as const)}</p></header>
            <div className="bo-settings-content">
              {settingsSection === "profile" && <>
                <div className="bo-settings-profile"><div className="bo-settings-avatar"><AccountAvatar userId={account.id} displayName={account.display_name} src={avatarUrl} alt={account.display_name} /><button type="button" disabled={avatarSaving} onClick={() => avatarInput.current?.click()} aria-label={t("admin.uploadImage")} title={t("admin.uploadImage")}><Camera size={14} /></button><input ref={avatarInput} type="file" accept="image/png,image/jpeg,image/webp" onChange={(event) => { void uploadAvatar(event.target.files?.[0]); event.target.value = ""; }} /></div><div><strong>{account.display_name}</strong><small>{t("admin.imageHelp")}</small></div></div>
                <div className="bo-settings-fields"><div className="bo-settings-readonly"><small>{t("users.fullName")}</small><strong>{account.display_name}</strong></div><div className="bo-settings-readonly"><small>{t("users.email")}</small><strong>{account.email}</strong></div><div className="bo-settings-readonly"><small>{t("users.role")}</small><strong>{account.roles.join(", ") || account.role}</strong></div></div>
                <Card className="w-full max-w-xl border-zinc-200 dark:border-zinc-700 dark:bg-zinc-900">
                  <CardHeader className="border-b border-zinc-200 p-5 dark:border-zinc-700">
                    <CardTitle>{t("admin.changePassword")}</CardTitle>
                    <CardDescription className="dark:text-zinc-400">{t("admin.changePasswordDescription")}</CardDescription>
                  </CardHeader>
                  <form onSubmit={(event) => { event.preventDefault(); setPasswordError(""); passwordMutation.mutate(); }}>
                    <CardContent className="grid gap-5 pt-5 sm:grid-cols-2">
                      <div className="grid content-start gap-2"><Label className="text-zinc-700 dark:text-zinc-300" htmlFor="admin-current-password">{t("password.current")}</Label><Input id="admin-current-password" type="password" autoComplete="current-password" required value={currentPassword} onChange={(event) => setCurrentPassword(event.target.value)} /></div>
                      <div className="grid content-start gap-2"><Label className="text-zinc-700 dark:text-zinc-300" htmlFor="admin-next-password">{t("users.temporaryPassword")}</Label><Input id="admin-next-password" type="password" autoComplete="new-password" minLength={12} required value={nextPassword} onChange={(event) => setNextPassword(event.target.value)} /></div>
                      {passwordError && <p className="rounded-md border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-700 dark:border-rose-900 dark:bg-rose-950/40 dark:text-rose-300 sm:col-span-2" role="alert">{passwordError === "unauthenticated" ? t("admin.currentPasswordIncorrect") : passwordError === "invalid_input" ? t("admin.newPasswordRequirements") : t("admin.passwordUpdateError")}</p>}
                      <div className="flex justify-end border-t border-zinc-200 pt-3 dark:border-zinc-700 sm:col-span-2"><Button type="submit" disabled={passwordMutation.isPending}>{passwordMutation.isPending ? t("users.saving") : t("password.update")}</Button></div>
                    </CardContent>
                  </form>
                </Card>
              </>}
              {settingsSection === "access" && <div className="bo-settings-readonly"><small>{t("users.assignedRoles")} &amp; {t("users.permissions")}</small><strong>{account.roles.join(", ") || account.role}</strong><p>{account.permissions.join(", ") || t("admin.noPermissions")}</p></div>}
              {settingsSection === "appearance" && <fieldset className="grid min-w-0 gap-2 border-0 p-0">
                <legend className="text-sm font-medium text-zinc-900 dark:text-zinc-100">{t("admin.theme")}</legend>
                <p className="text-sm text-zinc-500 dark:text-zinc-400">{t("admin.themeHelp")}</p>
                <div className="grid max-w-xl grid-cols-3 gap-3 pt-2" role="radiogroup" aria-label={t("admin.theme")}>
                  {(["light", "dark", "system"] as const).map((value) => <button
                    key={value}
                    type="button"
                    role="radio"
                    aria-checked={theme === value}
                    className={`grid min-w-0 gap-2 rounded-md border-2 p-2 text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-zinc-500 ${theme === value ? "border-zinc-900 dark:border-zinc-100" : "border-zinc-200 hover:border-zinc-400 dark:border-zinc-700 dark:hover:border-zinc-500"}`}
                    onClick={() => setTheme(value)}
                  >
                    <span className={`grid h-[114px] content-stretch gap-2 rounded-md border p-2 ${value === "dark" ? "border-zinc-700 bg-slate-950" : value === "system" ? "border-zinc-300 bg-gradient-to-r from-zinc-100 from-50% to-slate-950 to-50%" : "border-zinc-200 bg-zinc-100"}`}>
                      <span className={`grid flex-1 content-center gap-2 rounded bg-white p-2 shadow-sm ${value === "dark" ? "!bg-slate-800" : value === "system" ? "bg-gradient-to-r from-white from-50% to-slate-800 to-50%" : ""}`}><i className={`h-1.5 w-3/4 rounded-full ${value === "dark" ? "bg-slate-400" : value === "system" ? "bg-gradient-to-r from-zinc-300 from-50% to-slate-400 to-50%" : "bg-zinc-300"}`} /><i className={`h-1.5 w-[88%] rounded-full ${value === "dark" ? "bg-slate-400" : value === "system" ? "bg-gradient-to-r from-zinc-300 from-50% to-slate-400 to-50%" : "bg-zinc-300"}`} /></span>
                      <span className={`flex h-7 items-center gap-2 rounded px-2 shadow-sm ${value === "dark" ? "bg-slate-800" : value === "system" ? "bg-gradient-to-r from-white from-50% to-slate-800 to-50%" : "bg-white"}`}><i className={`size-3.5 rounded-full ${value === "dark" ? "bg-slate-400" : value === "system" ? "bg-gradient-to-r from-zinc-300 from-50% to-slate-400 to-50%" : "bg-zinc-300"}`} /><i className={`h-1.5 w-1/2 rounded-full ${value === "dark" ? "bg-slate-400" : value === "system" ? "bg-gradient-to-r from-zinc-300 from-50% to-slate-400 to-50%" : "bg-zinc-300"}`} /></span>
                    </span>
                    <span className="flex min-h-9 items-center justify-center text-zinc-700 dark:text-zinc-200">{t(`common.${value}` as const)}</span>
                  </button>)}
                </div>
              </fieldset>}
              {settingsSection === "notifications" && <p className="bo-settings-unavailable">{t("admin.notificationsUnavailable")}</p>}
              {settingsSection === "display" && <div className="bo-settings-language"><div><strong><Languages size={16} />{t("common.language")}</strong><p>{t("admin.localeHelp")}</p></div><span>{t("admin.browserDefault")}</span></div>}
            </div>
          </section>
        </div>
      </>}
    </section>
        </main>
      </div>
      {searchOpen && <GlobalAdminSearch
        inputRef={globalSearchInput}
        query={globalSearch}
        pages={searchPages}
        users={searchUsers}
        onQueryChange={setGlobalSearch}
        onNavigate={(destination) => { onNavigate(destination); setGlobalSearch(""); }}
        onCatalog={() => { onCatalog(); setGlobalSearch(""); }}
        onClose={() => { setSearchOpen(false); setGlobalSearch(""); }}
      />}
    </div>
  );
}

function UsersAdminMetric({ title, value, detail, icon: Icon, color }: {
  title: string;
  value: number | string;
  detail: string;
  icon: typeof Users;
  color: string;
}) {
  return <article className="bo-metric"><div className="bo-metric-top"><span><Icon size={15} />{title}</span><span className="bo-metric-info" aria-hidden="true">i</span></div><div className="bo-metric-bottom"><div><strong>{typeof value === "number" ? value.toLocaleString() : value}</strong><small>{detail}</small></div><svg viewBox="0 0 100 36" aria-hidden="true"><path d="M 0 25 L 18 19 L 36 22 L 54 12 L 72 17 L 100 6" fill="none" stroke={color} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg></div></article>;
}

function UserAvatar({ user }: { user: Account }) {
  const [failed, setFailed] = useState(false);
  const initials = user.display_name.trim().split(/\s+/).slice(0, 2).map((part) => part[0]?.toLocaleUpperCase() ?? "").join("");
  return <span className="bo-users-avatar" aria-hidden="true">{!failed ? <img src={`/api/v1/admin/users/${encodeURIComponent(user.id)}/avatar`} alt="" loading="lazy" onError={() => setFailed(true)} /> : initials}</span>;
}
