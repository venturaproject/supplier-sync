import { useState } from "react";
import { t } from "../i18n";

export function usePersistentSidebar(storageKey: string) {
  const [collapsed, setCollapsed] = useState(() => window.localStorage.getItem(storageKey) === "true");
  const toggle = () => setCollapsed((value) => {
    const next = !value;
    window.localStorage.setItem(storageKey, String(next));
    return next;
  });
  return { collapsed, toggle };
}

export function SidebarToggle({
  collapsed,
  onToggle,
  controls,
  className = "sidebar-toggle",
}: {
  collapsed: boolean;
  onToggle: () => void;
  controls: string;
  className?: string;
}) {
  const label = collapsed ? t("common.expandMenu") : t("common.collapseMenu");
  return <button
    className={className}
    type="button"
    aria-label={label}
    title={label}
    aria-controls={controls}
    aria-expanded={!collapsed}
    onClick={onToggle}
  >
    <svg aria-hidden="true" viewBox="0 0 32 32" fill="none" className="bo-sidebar-toggle-icon">
      <rect x="3.75" y="5.25" width="24.5" height="21.5" rx="5" stroke="currentColor" strokeWidth="2" />
      <path d="M16 6.25v19.5" stroke="currentColor" strokeWidth="2" />
    </svg>
  </button>;
}
