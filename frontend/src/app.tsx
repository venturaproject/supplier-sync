import { Suspense, lazy } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Navigate, useLocation, useNavigate } from "react-router-dom";
import { t } from "./i18n";
import { authApi } from "./services/auth-api";
import { LoginPage } from "./features/auth/login-page";
import { McpConsentPage } from "./features/mcp/mcp-consent-page";
const CatalogDashboard = lazy(() => import("./features/catalog/catalog-dashboard").then(({ CatalogDashboard: page }) => ({ default: page })));

const AdminPanel = lazy(() => import("./admin").then(({ AdminPanel: panel }) => ({ default: panel })));

export function App() {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const location = useLocation();
  const mcpOAuthReturn = new URLSearchParams(location.search).get("mcp_oauth_return");
  const auth = useQuery({
    queryKey: ["auth"],
    queryFn: authApi.currentAccount,
    retry: false,
  });
  if (auth.data) {
    const account = auth.data;
    if (location.pathname === "/oauth/consent") return <McpConsentPage />;
    const onLogout = () => {
      queryClient.setQueryData(["auth"], null);
      navigate("/login", { replace: true });
    };
    if (location.pathname === "/" || location.pathname === "/login") {
      return <Navigate to={account.permissions.includes("users:read") ? "/admin/dashboard" : "/catalog"} replace />;
    }
    if (location.pathname.startsWith("/admin")) {
      if (!account.permissions.includes("users:read")) return <Navigate to="/catalog" replace />;
      const userRoute = location.pathname === "/admin/users/new" ? null : location.pathname.match(/^\/admin\/users\/([^/]+)(\/edit)?$/);
      const page = location.pathname === "/admin/users" || location.pathname === "/admin/users/new" || Boolean(userRoute)
        ? "users"
        : location.pathname === "/admin/roles"
          ? "roles"
          : location.pathname === "/admin/api-clients"
            ? "api-clients"
          : location.pathname === "/admin/permissions"
            ? "permissions"
            : location.pathname === "/admin/settings"
              ? "settings"
              : location.pathname === "/admin/dashboard" || location.pathname === "/admin"
                ? "dashboard"
                : null;
      if (!page) return <Navigate to="/admin/dashboard" replace />;
      if (location.pathname === "/admin") return <Navigate to="/admin/dashboard" replace />;
      return <Suspense fallback={<main className="bo-page"><p className="muted">{t("common.checkingSession")}</p></main>}><AdminPanel
        account={account}
        page={page}
        createUserRoute={location.pathname === "/admin/users/new"}
        userId={userRoute ? decodeURIComponent(userRoute[1]) : null}
        userMode={userRoute ? userRoute[2] ? "edit" : "view" : null}
        onLogout={onLogout}
        onNavigate={(nextPage) => navigate(`/admin/${nextPage}`)}
        onNavigateCreate={() => navigate("/admin/users/new")}
        onNavigateUser={(userId, mode) => navigate(`/admin/users/${encodeURIComponent(userId)}${mode === "edit" ? "/edit" : ""}`)}
        onCatalog={() => navigate("/catalog")}
        onProducts={() => navigate("/products")}
        onExecutions={() => navigate("/executions")}
      /></Suspense>;
    }
    if (["/catalog", "/products", "/executions", "/alerts"].includes(location.pathname)) {
      const section = location.pathname === "/products"
        ? "products"
        : location.pathname === "/executions"
          ? "executions"
          : location.pathname === "/alerts"
            ? "alerts"
            : "suppliers";
      return <Suspense fallback={<main className="bo-page"><p className="muted">{t("common.checkingSession")}</p></main>}><CatalogDashboard account={account} onLogout={onLogout} section={section} onNavigate={navigate} /></Suspense>;
    }
    return <Navigate to={account.permissions.includes("users:read") ? "/admin/dashboard" : "/catalog"} replace />;
  }
  if (auth.isPending) {
      return <main className="auth-shell"><p className="muted">{t("common.checkingSession")}</p></main>;
  }
  if (location.pathname !== "/login" && location.pathname !== "/oauth/consent") {
    return <Navigate to="/login" replace />;
  }
  return <LoginPage onLogin={(account) => {
    queryClient.setQueryData(["auth"], account);
    const returnTo = mcpOAuthReturn ?? (
      location.pathname === "/oauth/consent" ? `${location.pathname}${location.search}` : null
    );
    if (returnTo?.startsWith("/api/oauth/authorize?") || returnTo?.startsWith("/oauth/consent?")) {
      window.location.assign(returnTo);
      return;
    }
    navigate(account.permissions.includes("users:read") ? "/admin/dashboard" : "/catalog", { replace: true });
  }} />;
}
