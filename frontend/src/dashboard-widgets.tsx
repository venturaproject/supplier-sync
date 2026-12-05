import { lazy, Suspense } from "react";
import { Activity, CircleAlert, Info, PackageCheck, RefreshCw } from "lucide-react";
import { t } from "./i18n";
import { Tooltip as UiTooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "./components/ui/tooltip";
const SyncRunsChart = lazy(() => import("./features/dashboard/sync-runs-chart").then(({ SyncRunsChart: chart }) => ({ default: chart })));

export type SyncRunSummary = {
  id: string;
  source_id: string;
  status: "running" | "succeeded" | "failed";
  started_at: string;
  fetched_count: number;
};

export type SyncSourceSummary = {
  id: string;
  name: string;
  enabled: boolean;
  sync_interval_minutes: number | null;
  last_synced_at: string | null;
};

function sparkline(values: number[]) {
  if (!values.length) return "";
  const min = Math.min(...values);
  const max = Math.max(...values);
  const range = max - min;
  return values.map((value, index) => {
    const x = index / Math.max(values.length - 1, 1) * 100;
    const y = range === 0 ? 18 : 32 - (value - min) / range * 26;
    return `${index === 0 ? "M" : "L"} ${x.toFixed(2)} ${y.toFixed(2)}`;
  }).join(" ");
}

function Metric({ title, value, detail, tooltip, values, color, icon: Icon }: {
  title: string;
  value: string;
  detail: string;
  tooltip: string;
  values: number[];
  color: string;
  icon: typeof Activity;
}) {
  const path = sparkline(values);
  return <article className="bo-metric">
    <div className="bo-metric-top"><span><Icon size={15} />{title}</span><TooltipProvider delayDuration={150}><UiTooltip><TooltipTrigger asChild><button type="button" className="bo-metric-info" aria-label={tooltip}><Info size={13} /></button></TooltipTrigger><TooltipContent side="left">{tooltip}</TooltipContent></UiTooltip></TooltipProvider></div>
    <div className="bo-metric-bottom">
      <div><strong>{value}</strong><small>{detail}</small></div>
      {path && <svg viewBox="0 0 100 36" aria-hidden="true"><path d={path} fill="none" stroke={color} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />{values.length === 1 && <circle cx="50" cy="18" r="3" fill={color} />}</svg>}
    </div>
  </article>;
}

export function SyncDashboardWidgets({ runs, sources, isPending, isError }: {
  runs: SyncRunSummary[] | undefined;
  sources: SyncSourceSummary[] | undefined;
  isPending: boolean;
  isError: boolean;
}) {
  const orderedRuns = [...(runs ?? [])].sort((a, b) => Date.parse(a.started_at) - Date.parse(b.started_at));
  const succeeded = orderedRuns.filter((run) => run.status === "succeeded");
  const failed = orderedRuns.filter((run) => run.status === "failed");
  const importedProducts = orderedRuns.reduce((total, run) => total + run.fetched_count, 0);
  const chartData = orderedRuns.map((run) => ({
    ...run,
    label: new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" }).format(new Date(run.started_at)),
    sourceName: sources?.find((source) => source.id === run.source_id)?.name ?? t("sync.unknownSource"),
  }));
  const enabledSources = (sources ?? []).filter((source) => source.enabled);

  return <>
    <section className="sync-summary-section">
      <h2 className="sync-summary-title">{t("widget.overview")}</h2>
      <div className="bo-stats-grid">
        <Metric title={t("widget.successful")} value={isPending ? "—" : String(succeeded.length)} detail={t("widget.latestRecorded")} tooltip={t("widget.successfulTooltip")} values={orderedRuns.map((run) => run.status === "succeeded" ? 1 : 0)} color="#10b981" icon={PackageCheck} />
        <Metric title={t("widget.productsFetched")} value={isPending ? "—" : importedProducts.toLocaleString()} detail={t("widget.acrossRuns")} tooltip={t("widget.productsTooltip")} values={orderedRuns.map((run) => run.fetched_count)} color="#6366f1" icon={RefreshCw} />
        <Metric title={t("widget.failed")} value={isPending ? "—" : String(failed.length)} detail={t("widget.latestRecorded")} tooltip={t("widget.failedTooltip")} values={orderedRuns.map((run) => run.status === "failed" ? 1 : 0)} color="#f97316" icon={CircleAlert} />
      </div>
    </section>
    <section className="bo-card sync-chart-card">
      <header className="bo-card-header !min-h-[88px] !px-6 !py-5"><div><h2 className="!mb-1 !text-base !font-semibold !text-zinc-900 dark:!text-zinc-100">{t("widget.recentActivity")}</h2><p className="!text-sm !text-zinc-500 dark:!text-zinc-400">{t("widget.chartDescription")}</p></div><span className="bo-count-badge !px-3 !py-1.5 !text-xs">{orderedRuns.length} {t("widget.runs")}</span></header>
      {isError ? <p className="bo-empty" role="alert">{t("widget.loadError")}</p> : orderedRuns.length === 0 && !isPending
        ? <p className="bo-empty">{t("widget.empty")}</p>
        : <div className="px-6 py-5">
          <div className="h-[340px] w-full" role="group" aria-label={t("widget.chartLabel")}>
            {!orderedRuns.length && isPending
              ? <div className="flex h-full items-center justify-center gap-2 text-xs text-zinc-500"><Activity size={16} />{t("widget.loading")}</div>
              : <Suspense fallback={<div className="flex h-full items-center justify-center gap-2 text-xs text-zinc-500"><Activity size={16} />{t("widget.loading")}</div>}>
                <SyncRunsChart data={chartData} />
              </Suspense>}
          </div>
        </div>}
    </section>
    <section className="bo-card">
      <header className="bo-card-header"><div><h2>{t("widget.sourceStatus")}</h2><p>{t("widget.sourceStatusDescription")}</p></div><span className="bo-count-badge">{enabledSources.length} {t("widget.enabledSources").toLowerCase()}</span></header>
      {(sources ?? []).length === 0 ? <p className="bo-empty">{t("widget.noSources")}</p> : <div className="divide-y divide-zinc-100 dark:divide-zinc-800">{sources?.map((source) => {
        const latestRun = [...orderedRuns].reverse().find((run) => run.source_id === source.id);
        const intervalLabel = source.sync_interval_minutes === null
          ? t("sources.manualOnly")
          : t("sources.frequencyHours", { hours: String(source.sync_interval_minutes / 60) });
        return <article className="grid gap-2 px-4 py-3 sm:grid-cols-[minmax(150px,1fr)_minmax(130px,0.8fr)_minmax(160px,1fr)_minmax(140px,0.8fr)] sm:items-center" key={source.id}>
          <div className="flex min-w-0 items-center gap-2"><span className={`size-2 shrink-0 rounded-full ${source.enabled ? "bg-emerald-500" : "bg-zinc-300 dark:bg-zinc-600"}`} /><strong className="truncate text-[13px] font-semibold text-zinc-900 dark:text-zinc-100">{source.name}</strong></div>
          <span className="text-xs text-zinc-500 dark:text-zinc-400">{source.enabled ? intervalLabel : t("sources.disabled")}</span>
          <span className={`text-xs ${latestRun?.status === "failed" ? "text-rose-700 dark:text-rose-300" : "text-zinc-600 dark:text-zinc-300"}`}>{latestRun ? `${t(`sync.${latestRun.status}` as const)} · ${latestRun.fetched_count} ${t("sync.products").toLowerCase()}` : t("widget.noRuns")}</span>
          <time className="text-xs text-zinc-500 dark:text-zinc-400">{source.last_synced_at ? new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(new Date(source.last_synced_at)) : "—"}</time>
        </article>;
      })}</div>}
    </section>
  </>;
}
