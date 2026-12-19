import { useEffect, useState } from "react";
import { useLocation } from "react-router-dom";
import { ArrowUpRight, Check, LoaderCircle, LockKeyhole } from "lucide-react";
import { Badge } from "../../components/ui/badge";
import { Button } from "../../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../../components/ui/card";
import { t } from "../../i18n";

type ConsentDetails = {
  clientName: string;
  scopes: string[];
  userEmail: string;
};

type LoadState = {
  requestKey: string;
  details?: ConsentDetails;
  error?: string;
};

export function McpConsentPage() {
  const location = useLocation();
  const query = new URLSearchParams(location.search);
  const requestId = query.get("request_id") ?? "";
  const csrf = query.get("csrf") ?? "";
  const requestKey = `${requestId}:${csrf}`;
  const validParameters = /^[0-9a-f-]{36}$/i.test(requestId) && /^[A-Za-z0-9_-]{40,64}$/.test(csrf);
  const [loadState, setLoadState] = useState<LoadState | null>(null);
  const [busy, setBusy] = useState<"approve" | "deny" | null>(null);
  const [decisionError, setDecisionError] = useState("");

  useEffect(() => {
    let active = true;
    if (!validParameters) return;

    const params = new URLSearchParams({ request_id: requestId, csrf });
    void fetch(`/api/oauth/authorize/details?${params}`)
      .then(async (response) => {
        const payload = (await response.json()) as ConsentDetails | { error?: string };
        if (!response.ok || !("clientName" in payload) || !Array.isArray(payload.scopes)) {
          throw new Error("invalid_consent_request");
        }
        if (typeof payload.userEmail !== "string") throw new Error("invalid_consent_request");
        if (active) setLoadState({ requestKey, details: payload });
      })
      .catch(() => {
        if (active) setLoadState({ requestKey, error: t("mcp.consentInvalid") });
      });

    return () => {
      active = false;
    };
  }, [csrf, requestId, requestKey, validParameters]);

  const details = loadState?.requestKey === requestKey ? loadState.details : undefined;
  const loading = validParameters && loadState?.requestKey !== requestKey;
  const error = decisionError || (
    !validParameters
      ? t("mcp.consentInvalid")
      : loadState?.requestKey === requestKey
        ? loadState.error ?? ""
        : ""
  );

  const decide = async (decision: "approve" | "deny") => {
    if (!details || busy) return;
    setBusy(decision);
    setDecisionError("");
    try {
      const response = await fetch("/api/oauth/authorize/decision", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ request_id: requestId, csrf, decision }),
      });
      const payload = (await response.json()) as { redirectUrl?: string };
      if (!response.ok || typeof payload.redirectUrl !== "string") {
        throw new Error("consent_decision_failed");
      }
      window.location.assign(payload.redirectUrl);
    } catch {
      setDecisionError(t("mcp.consentDecisionFailed"));
      setBusy(null);
    }
  };

  return (
    <main className="auth-shell flex min-h-svh items-center justify-center px-4 py-10">
      <div className="w-full max-w-xl">
        <div className="mb-5 flex items-center gap-3 px-1">
          <span className="grid size-9 place-items-center rounded-lg bg-zinc-900 text-lg font-bold text-white">S</span>
          <span className="text-lg font-bold tracking-tight">Supplier Sync</span>
        </div>
        <Card>
          {loading ? (
            <CardContent className="flex min-h-56 items-center justify-center gap-3 text-sm text-muted-foreground">
              <LoaderCircle className="size-5 animate-spin" aria-hidden="true" />
              {t("mcp.consentLoading")}
            </CardContent>
          ) : error || !details ? (
            <CardHeader>
              <CardTitle>{t("mcp.consentTitle")}</CardTitle>
              <CardDescription role="alert">{error || t("mcp.consentInvalid")}</CardDescription>
            </CardHeader>
          ) : (
            <>
              <CardHeader className="space-y-3">
                <div className="flex items-center gap-2 text-sm text-muted-foreground">
                  <LockKeyhole className="size-4" aria-hidden="true" />
                  {t("mcp.consentEyebrow")}
                </div>
                <CardTitle>{t("mcp.consentTitle")}</CardTitle>
                <CardDescription className="leading-relaxed">
                  {t("mcp.consentIntro")}{" "}
                  <span className="font-semibold text-foreground">{details.clientName}</span>{" "}
                  {t("mcp.consentOutro")}
                </CardDescription>
                <p className="text-xs text-muted-foreground">
                  {t("mcp.consentAccount")} <span className="font-medium text-foreground">{details.userEmail}</span>
                </p>
              </CardHeader>
              <CardContent className="space-y-4">
                {details.scopes.map((scope) => (
                  scope === "catalog:read" ? (
                    <div key={scope} className="flex items-center gap-3 rounded-lg border p-4">
                      <span className="grid size-9 shrink-0 place-items-center rounded-md bg-muted text-foreground">
                        <ArrowUpRight className="size-4" aria-hidden="true" />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block text-sm font-medium">{t("mcp.catalogRead")}</span>
                        <span className="mt-1 block text-xs text-muted-foreground">
                          {t("mcp.catalogReadDescription")}
                        </span>
                      </span>
                      <Badge variant="secondary" className="shrink-0">{t("mcp.readOnly")}</Badge>
                    </div>
                  ) : null
                ))}
                <div className="flex gap-3 rounded-lg bg-muted/60 p-4 text-sm text-muted-foreground">
                  <Check className="mt-0.5 size-4 shrink-0 text-foreground" aria-hidden="true" />
                  <p>{t("mcp.readOnlyNotice")}</p>
                </div>
                {error && <p className="text-sm text-destructive" role="alert">{error}</p>}
                <div className="flex flex-col-reverse gap-2 pt-2 sm:flex-row sm:justify-end">
                  <Button
                    type="button"
                    variant="outline"
                    className="w-full sm:w-auto"
                    disabled={busy !== null}
                    onClick={() => void decide("deny")}
                  >
                    {busy === "deny" ? t("mcp.consentDenying") : t("mcp.consentDeny")}
                  </Button>
                  <Button
                    type="button"
                    className="w-full sm:w-auto"
                    disabled={busy !== null}
                    onClick={() => void decide("approve")}
                  >
                    {busy === "approve" ? t("mcp.consentApproving") : t("mcp.consentApprove")}
                  </Button>
                </div>
              </CardContent>
            </>
          )}
        </Card>
      </div>
    </main>
  );
}
