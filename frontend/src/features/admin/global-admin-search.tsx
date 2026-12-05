import { LayoutDashboard, Package, Search, Settings, UserRound, Users } from "lucide-react";
import type { Account } from "../../domain/models";
import { t } from "../../i18n";

export type AdminDestination = "dashboard" | "users" | "api-clients" | "roles" | "permissions" | "settings";
type SearchPage = { page: AdminDestination; label: string; description: string };

export function GlobalAdminSearch({
  inputRef,
  query,
  pages,
  users,
  onQueryChange,
  onNavigate,
  onCatalog,
  onClose,
}: {
  inputRef: React.RefObject<HTMLInputElement | null>;
  query: string;
  pages: SearchPage[];
  users: Account[];
  onQueryChange: (value: string) => void;
  onNavigate: (page: AdminDestination) => void;
  onCatalog: () => void;
  onClose: () => void;
}) {
  const searchText = query.trim().toLowerCase();
  const catalogMatches = `${t("admin.supplierCatalog")} ${t("products.title")} ${t("sync.nav")}`.toLowerCase().includes(searchText);
  const closeAnd = (action: () => void) => {
    action();
    onClose();
  };
  return (
    <div className="bo-search-overlay" role="presentation" onMouseDown={(event) => { if (event.target === event.currentTarget) onClose(); }}>
      <section className="bo-search-dialog" role="dialog" aria-modal="true" aria-label={t("admin.searchDialog")}>
        <label className="bo-search-dialog-input"><Search size={18} /><input ref={inputRef} value={query} placeholder={t("admin.searchPlaceholder")} onChange={(event) => onQueryChange(event.target.value)} onKeyDown={(event) => { if (event.key === "Escape") onClose(); }} /><kbd>{t("common.escape")}</kbd></label>
        <div className="bo-search-dialog-results">
          {!searchText ? <p>{t("admin.searchHelp")}</p> : <>
            {pages.length > 0 && <section className="bo-search-result-group"><h3><LayoutDashboard size={14} />{t("admin.searchSections")}</h3>{pages.map((result) => <button key={result.page} type="button" onClick={() => closeAnd(() => onNavigate(result.page))}><span className="bo-search-result-icon"><Settings size={15} /></span><span><strong>{result.label}</strong><small>{result.description}</small></span><small>{t("admin.openSearchResult")}</small></button>)}</section>}
            {catalogMatches && <section className="bo-search-result-group"><h3><Package size={14} />{t("admin.catalogGroup")}</h3><button type="button" onClick={() => closeAnd(onCatalog)}><span className="bo-search-result-icon"><Package size={15} /></span><span><strong>{t("admin.supplierCatalog")}</strong><small>{t("admin.catalogDescription")}</small></span><small>{t("admin.openSearchResult")}</small></button></section>}
            {users.length > 0 && <section className="bo-search-result-group"><h3><Users size={14} />{t("admin.usersGroup")}</h3>{users.map((user) => <button key={user.id} type="button" onClick={() => closeAnd(() => { onQueryChange(user.email); onNavigate("users"); })}><span className="bo-search-result-icon"><UserRound size={15} /></span><span><strong>{user.display_name}</strong><small>{user.email}</small></span><small>{t("admin.usersGroup")}</small></button>)}</section>}
            {pages.length === 0 && users.length === 0 && !catalogMatches && <p>{t("admin.noSearchResults")}</p>}
          </>}
        </div>
      </section>
    </div>
  );
}
